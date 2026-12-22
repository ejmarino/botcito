//! One GET with WinHTTP, which uses Windows' own TLS, certificates and proxy
//! settings (design D6). Redirects are not followed by WinHTTP: [`fetch`]
//! follows them by the rules of [`net::follow`].

use super::net::{self, Url};
use std::sync::atomic::{AtomicBool, Ordering};

/// Seconds to find and connect to the server.
pub const CONNECT_SECS: i32 = 10;
/// Seconds without data before giving up.
pub const IDLE_SECS: i32 = 15;
const MAX_REDIRECTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// No network, or the server can't be found or reached.
    Offline,
    /// The server stopped answering.
    Timeout,
    /// A secure connection could not be made (certificate, TLS).
    Secure,
    /// The server answered with this status.
    Status(u16),
    /// A redirect to a place that is not allowed, or too many.
    Redirect,
    /// More than allowed.
    TooBig,
    Canceled,
    /// Anything else, for the log.
    Other(String),
}

/// What came back.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// The body went to the sink.
    Body,
    /// 404: nothing published there now.
    NotFound,
}

pub type Sink<'a> = dyn FnMut(&[u8]) -> Result<(), FetchError> + 'a;

/// GETs `url`, following allowed redirects, and gives the body to `sink`
/// in pieces. Stops when the body would pass `max` bytes or `cancel` is set.
pub fn fetch(
    url: &Url,
    user_agent: &str,
    max: u64,
    sink: &mut Sink,
    cancel: &AtomicBool,
) -> Result<Fetched, FetchError> {
    let mut url = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(FetchError::Canceled);
        }
        match get_once(&url, user_agent, max, sink, cancel)? {
            Answer::Body => return Ok(Fetched::Body),
            Answer::NotFound => return Ok(Fetched::NotFound),
            Answer::Redirect(location) => {
                url = net::follow(&url, &location).ok_or(FetchError::Redirect)?;
            }
        }
    }
    Err(FetchError::Redirect)
}

enum Answer {
    Body,
    NotFound,
    Redirect(String),
}

#[cfg(windows)]
fn get_once(
    url: &Url,
    user_agent: &str,
    max: u64,
    sink: &mut Sink,
    cancel: &AtomicBool,
) -> Result<Answer, FetchError> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR};

    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a handle WinHTTP gave and nobody closed yet.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    fn check(h: *mut core::ffi::c_void) -> Result<Handle, FetchError> {
        if h.is_null() {
            Err(error(windows::core::Error::from_thread()))
        } else {
            Ok(Handle(h))
        }
    }
    fn error(e: windows::core::Error) -> FetchError {
        match (e.code().0 as u32) & 0xffff {
            12002 => FetchError::Timeout,
            12005..=12007 | 12029..=12031 => FetchError::Offline,
            12037..=12045 | 12057 | 12157 | 12169 | 12175 => FetchError::Secure,
            _ => FetchError::Other(e.to_string()),
        }
    }
    fn header(req: &Handle, level: u32) -> Option<String> {
        let mut len = 0u32;
        let mut index = 0u32;
        // SAFETY: asks only for the length.
        unsafe {
            let _ = WinHttpQueryHeaders(req.0, level, PCWSTR::null(), None, &mut len, &mut index);
        }
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
        let mut index = 0u32;
        // SAFETY: `buf` has at least `len` bytes.
        unsafe {
            WinHttpQueryHeaders(
                req.0,
                level,
                PCWSTR::null(),
                Some(buf.as_mut_ptr().cast()),
                &mut len,
                &mut index,
            )
            .ok()?;
        }
        buf.truncate(len as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }

    // SAFETY: plain WinHTTP calls; every handle is closed by `Handle`, the
    // children before their parents (they are dropped in reverse order).
    unsafe {
        let session = check(WinHttpOpen(
            &HSTRING::from(user_agent),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        let connect_ms = CONNECT_SECS * 1000;
        let idle_ms = IDLE_SECS * 1000;
        WinHttpSetTimeouts(session.0, connect_ms, connect_ms, idle_ms, idle_ms).map_err(error)?;
        let connect = check(WinHttpConnect(
            session.0,
            &HSTRING::from(url.host.as_str()),
            url.port,
            0,
        ))?;
        let flags = if url.https {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = check(WinHttpOpenRequest(
            connect.0,
            &HSTRING::from("GET"),
            &HSTRING::from(url.path.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ))?;
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        WinHttpSetOption(Some(req.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never))
            .map_err(error)?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(error)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(error)?;

        let status: u16 = header(&req, WINHTTP_QUERY_STATUS_CODE)
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| FetchError::Other("no status".into()))?;
        match status {
            200 => {}
            404 => return Ok(Answer::NotFound),
            301 | 302 | 303 | 307 | 308 => {
                let location = header(&req, WINHTTP_QUERY_LOCATION).ok_or(FetchError::Redirect)?;
                return Ok(Answer::Redirect(location));
            }
            other => return Err(FetchError::Status(other)),
        }
        if let Some(length) =
            header(&req, WINHTTP_QUERY_CONTENT_LENGTH).and_then(|s| s.trim().parse::<u64>().ok())
            && length > max
        {
            return Err(FetchError::TooBig);
        }
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(FetchError::Canceled);
            }
            let mut read = 0u32;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read)
                .map_err(error)?;
            if read == 0 {
                return Ok(Answer::Body);
            }
            total += u64::from(read);
            if total > max {
                return Err(FetchError::TooBig);
            }
            sink(&buf[..read as usize])?;
        }
    }
}

#[cfg(not(windows))]
fn get_once(
    _url: &Url,
    _user_agent: &str,
    _max: u64,
    _sink: &mut Sink,
    _cancel: &AtomicBool,
) -> Result<Answer, FetchError> {
    Err(FetchError::Other("updates are only for Windows".into()))
}

/// A server on 127.0.0.1 for the tests.
#[cfg(all(test, windows))]
pub(crate) mod test_server {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    /// Answers each connection with the next response of the list, and
    /// returns its address (`http://127.0.0.1:<port>`). A response that
    /// starts with `SLOW` sends the rest and then nothing for a while.
    pub fn serve(responses: Vec<Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                if let Some(rest) = response.strip_prefix(b"SLOW") {
                    let _ = stream.write_all(rest);
                    // Far longer than the test's limit, so a slow CI runner
                    // still sees the timeout and never the server giving up.
                    std::thread::sleep(Duration::from_secs(super::IDLE_SECS as u64 + 30));
                } else {
                    let _ = stream.write_all(&response);
                }
            }
        });
        addr
    }

    pub fn ok(body: &[u8]) -> Vec<u8> {
        let mut r = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        r.extend_from_slice(body);
        r
    }

    pub fn status(code: u16, extra: &str) -> Vec<u8> {
        format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n{extra}\r\n")
            .into_bytes()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::test_server::{ok, serve, status};
    use super::*;
    use std::net::TcpListener;
    use std::time::Duration;

    fn get(url: &str, max: u64) -> (Result<Fetched, FetchError>, Vec<u8>) {
        let mut body = Vec::new();
        let cancel = AtomicBool::new(false);
        let r = fetch(
            &Url::parse(url).unwrap(),
            "Botcito/test",
            max,
            &mut |b| {
                body.extend_from_slice(b);
                Ok(())
            },
            &cancel,
        );
        (r, body)
    }

    #[test]
    fn answers() {
        let base = serve(vec![
            ok(b"hello"),
            status(404, ""),
            status(500, ""),
            status(302, "Location: /moved\r\n"),
            ok(b"moved here"),
            status(302, "Location: https://example.com/x\r\n"),
            ok(&[7u8; 100]),
        ]);
        let url = format!("{base}/a");
        assert_eq!(get(&url, 1000), (Ok(Fetched::Body), b"hello".to_vec()));
        assert_eq!(get(&url, 1000).0, Ok(Fetched::NotFound));
        assert_eq!(get(&url, 1000).0, Err(FetchError::Status(500)));
        assert_eq!(get(&url, 1000), (Ok(Fetched::Body), b"moved here".to_vec()));
        assert_eq!(get(&url, 1000).0, Err(FetchError::Redirect));
        assert_eq!(get(&url, 99).0, Err(FetchError::TooBig));
    }

    #[test]
    fn too_big_without_length() {
        let mut r = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
        r.extend_from_slice(&[1u8; 5000]);
        let base = serve(vec![r]);
        assert_eq!(get(&format!("{base}/a"), 4000).0, Err(FetchError::TooBig));
    }

    #[test]
    fn nobody_there() {
        // A port that was free a moment ago.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let url = format!("http://127.0.0.1:{port}/a");
        assert_eq!(get(&url, 10).0, Err(FetchError::Offline));
    }

    #[test]
    fn slow_server_times_out() {
        let base = serve(vec![
            b"SLOWHTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nabc".to_vec(),
        ]);
        let started = std::time::Instant::now();
        assert_eq!(get(&format!("{base}/a"), 1000).0, Err(FetchError::Timeout));
        // Wide margin: a loaded CI runner took more than IDLE_SECS + 4 s.
        // The test only has to prove the request does not hang.
        assert!(started.elapsed() < Duration::from_secs(IDLE_SECS as u64 + 20));
    }

    #[test]
    fn canceled() {
        let base = serve(vec![ok(&[1u8; 10])]);
        let cancel = AtomicBool::new(true);
        let r = fetch(
            &Url::parse(&base).unwrap(),
            "t",
            100,
            &mut |_| Ok(()),
            &cancel,
        );
        assert_eq!(r, Err(FetchError::Canceled));
    }
}
