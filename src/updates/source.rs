//! Where updates come from: the releases of ejmarino/botcito on github.com,
//! or, in debug builds only, a folder or a local server (design D3, D7, D10).

use super::http::{self, FetchError, Fetched, Sink};
use super::net::Url;
use super::version::Version;
use serde::Deserialize;
#[cfg(debug_assertions)]
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub const REPO: &str = "ejmarino/botcito";
/// The release of the main build.
pub const MAIN_TAG: &str = "alpha";
pub const DETAILS: &str = "botcito-update.json";
/// The largest details file that is read.
pub const MAX_DETAILS: u64 = 16 * 1024;
/// The largest installer that is downloaded.
pub const MAX_INSTALLER: u64 = 200 * 1024 * 1024;

fn base() -> String {
    format!("https://github.com/{REPO}/releases/")
}

/// Which builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Main,
    Release,
}

/// What `botcito-update.json` says, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    pub version: Version,
    pub channel: Channel,
    pub tag: String,
    pub commit: String,
    /// `2026-12-18T14:03:11Z`.
    pub date: String,
    pub name: String,
    pub size: u64,
    /// 64 lowercase hex digits.
    pub sha256: String,
}

impl Details {
    /// The release page on GitHub, built from the tag.
    pub fn page(&self) -> String {
        format!("{}tag/{}", base(), self.tag)
    }

    /// `18 dic 2026`-style day, from `date`: `(year, month, day)`.
    pub fn day(&self) -> Option<(u32, u32, u32)> {
        let d = self.date.get(..10)?;
        let mut parts = d.split('-').map(|p| p.parse::<u32>().ok());
        Some((parts.next()??, parts.next()??, parts.next()??))
    }
}

/// Letters, digits, `.`, `_` and `-`, up to 64, as a tag or a file name.
pub fn safe_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && name != "."
        && name != ".."
}

#[derive(Deserialize)]
struct Raw {
    schema: u32,
    version: String,
    channel: String,
    tag: String,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    date: String,
    installer: RawInstaller,
}

#[derive(Deserialize)]
struct RawInstaller {
    name: String,
    size: u64,
    sha256: String,
}

/// Reads and checks a details file. `None`: not valid, ignored.
pub fn parse_details(bytes: &[u8]) -> Option<Details> {
    let raw: Raw = serde_json::from_slice(bytes).ok()?;
    let hex = |t: &str, len: usize| t.len() == len && t.bytes().all(|b| b.is_ascii_hexdigit());
    let date_ok = raw.date.is_empty()
        || (raw.date.len() <= 32
            && raw
                .date
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z')));
    let ok = raw.schema == 1
        && safe_name(&raw.tag)
        && safe_name(&raw.installer.name)
        && raw.installer.name.starts_with("botcito-setup-")
        && raw.installer.name.ends_with(".exe")
        && raw.installer.size > 0
        && raw.installer.size <= MAX_INSTALLER
        && hex(&raw.installer.sha256, 64)
        && (raw.commit.is_empty() || hex(&raw.commit, 40))
        && date_ok;
    let channel = match raw.channel.as_str() {
        "main" => Channel::Main,
        "release" => Channel::Release,
        _ => return None,
    };
    if !ok {
        return None;
    }
    Some(Details {
        version: Version::parse(&raw.version)?,
        channel,
        tag: raw.tag,
        commit: raw.commit.to_ascii_lowercase(),
        date: raw.date,
        name: raw.installer.name,
        size: raw.installer.size,
        sha256: raw.installer.sha256.to_ascii_lowercase(),
    })
}

/// Where the files are read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    GitHub,
    /// Debug builds: `<folder>\latest\X` and `<folder>\<tag>\X`.
    #[cfg(debug_assertions)]
    Folder(PathBuf),
    /// Debug builds: `http://127.0.0.1:<port>/`, with the paths of GitHub.
    #[cfg(debug_assertions)]
    Local(String),
}

impl Source {
    /// GitHub in release builds. In debug builds only what
    /// `BOTCITO_UPDATE_SOURCE` says (a folder, a loopback address, or
    /// `github` for the real one), and
    /// nothing without it, so a development build never offers updates.
    pub fn from_env() -> Option<Source> {
        #[cfg(debug_assertions)]
        {
            let value = std::env::var("BOTCITO_UPDATE_SOURCE").ok()?;
            Source::debug(&value)
        }
        #[cfg(not(debug_assertions))]
        Some(Source::GitHub)
    }

    #[cfg(debug_assertions)]
    fn debug(value: &str) -> Option<Source> {
        if value == "github" {
            return Some(Source::GitHub);
        }
        if value.starts_with("http://") {
            let url = Url::parse(value)?;
            let base = format!("http://127.0.0.1:{}/", url.port);
            return url.is_loopback().then_some(Source::Local(base));
        }
        (!value.is_empty()).then(|| Source::Folder(PathBuf::from(value)))
    }

    /// The path after `/releases/` of the details of a channel.
    pub fn details_path(channel: Channel) -> String {
        match channel {
            Channel::Release => format!("latest/download/{DETAILS}"),
            Channel::Main => format!("download/{MAIN_TAG}/{DETAILS}"),
        }
    }

    /// The path after `/releases/` of the installer of `details`.
    pub fn installer_path(details: &Details) -> String {
        format!("download/{}/{}", details.tag, details.name)
    }

    /// The address of a path after `/releases/`, for this source.
    fn url(&self, path: &str) -> Option<Url> {
        match self {
            Source::GitHub => Url::parse(&format!("{}{path}", base())),
            #[cfg(debug_assertions)]
            Source::Local(base) => Url::parse(&format!("{base}{path}")),
            #[cfg(debug_assertions)]
            Source::Folder(_) => None,
        }
    }

    /// Reads a path after `/releases/` into `sink`, up to `max` bytes.
    pub fn get(
        &self,
        path: &str,
        max: u64,
        sink: &mut Sink,
        cancel: &AtomicBool,
    ) -> Result<Fetched, FetchError> {
        #[cfg(debug_assertions)]
        if let Source::Folder(folder) = self {
            return read_folder(folder, path, max, sink, cancel);
        }
        let url = self
            .url(path)
            .ok_or_else(|| FetchError::Other(format!("bad path {path}")))?;
        http::fetch(&url, &user_agent(), max, sink, cancel)
    }

    /// The details of a channel: `None` when nothing is published there.
    pub fn details(
        &self,
        channel: Channel,
        cancel: &AtomicBool,
    ) -> Result<Option<Details>, FetchError> {
        let mut body = Vec::new();
        let got = self.get(
            &Source::details_path(channel),
            MAX_DETAILS,
            &mut |b| {
                body.extend_from_slice(b);
                Ok(())
            },
            cancel,
        )?;
        match got {
            Fetched::NotFound => Ok(None),
            Fetched::Body => parse_details(&body)
                .map(Some)
                .ok_or_else(|| FetchError::Other("not a valid details file".into())),
        }
    }
}

pub fn user_agent() -> String {
    format!("Botcito/{}", env!("BOTCITO_VERSION"))
}

/// The folder of a debug source: `latest/download/X` is `<folder>\latest\X`,
/// `download/<tag>/X` is `<folder>\<tag>\X`.
#[cfg(debug_assertions)]
fn read_folder(
    folder: &std::path::Path,
    path: &str,
    max: u64,
    sink: &mut Sink,
    cancel: &AtomicBool,
) -> Result<Fetched, FetchError> {
    use std::io::Read;
    let parts: Vec<&str> = path.split('/').collect();
    let file = match parts.as_slice() {
        ["latest", "download", name] if safe_name(name) => folder.join("latest").join(name),
        ["download", tag, name] if safe_name(tag) && safe_name(name) => folder.join(tag).join(name),
        _ => return Err(FetchError::Other(format!("bad path {path}"))),
    };
    let Ok(mut f) = std::fs::File::open(&file) else {
        return Ok(Fetched::NotFound);
    };
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(FetchError::Canceled);
        }
        let n = f
            .read(&mut buf)
            .map_err(|e| FetchError::Other(e.to_string()))?;
        if n == 0 {
            return Ok(Fetched::Body);
        }
        total += n as u64;
        if total > max {
            return Err(FetchError::TooBig);
        }
        sink(&buf[..n])?;
        // Slow enough to see the progress bar with a small file.
        if let Some(ms) = std::env::var("BOTCITO_UPDATE_SLOW_MS")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn details_json(version: &str, tag: &str, name: &str, size: u64, sha: &str) -> String {
        let channel = if tag == MAIN_TAG { "main" } else { "release" };
        format!(
            r#"{{"schema":1,"version":"{version}","channel":"{channel}","tag":"{tag}",
            "commit":"0123456789abcdef0123456789abcdef01234567","date":"2026-12-18T14:03:11Z",
            "installer":{{"name":"{name}","size":{size},"sha256":"{sha}"}}}}"#
        )
    }

    const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn valid_details() {
        let text = details_json(
            "1.2.4-alpha.0.5",
            "alpha",
            "botcito-setup-latest.exe",
            3,
            SHA,
        );
        let d = parse_details(text.as_bytes()).unwrap();
        assert_eq!(d.version, Version::parse("1.2.4-alpha.0.5").unwrap());
        assert_eq!(d.channel, Channel::Main);
        assert_eq!(
            d.page(),
            "https://github.com/ejmarino/botcito/releases/tag/alpha"
        );
        assert_eq!(d.day(), Some((2026, 12, 18)));
        assert_eq!(
            Source::installer_path(&d),
            "download/alpha/botcito-setup-latest.exe"
        );
    }

    #[test]
    fn invalid_details() {
        let good = |v, t, n, s| details_json(v, t, n, s, SHA);
        for bad in [
            good("1.2.3", "v1.2.3", "../evil.exe", 3),
            good("1.2.3", "v1.2.3", "https://x/y.exe", 3),
            good("1.2.3", "v1.2.3", "evil.exe", 3),
            good("1.2.3", "v1.2.3", "botcito-setup-1.2.3.msi", 3),
            good("1.2.3", "../x", "botcito-setup-1.2.3.exe", 3),
            good("1.2.3", "a/b", "botcito-setup-1.2.3.exe", 3),
            good("1.2", "v1.2.3", "botcito-setup-1.2.3.exe", 3),
            good("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 0),
            good(
                "1.2.3",
                "v1.2.3",
                "botcito-setup-1.2.3.exe",
                MAX_INSTALLER + 1,
            ),
            details_json("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3, "abc"),
            good("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3)
                .replace("\"schema\":1", "\"schema\":2"),
            good("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3).replace("release", "beta"),
            "not json".into(),
        ] {
            assert_eq!(parse_details(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn paths() {
        assert_eq!(
            Source::details_path(Channel::Release),
            "latest/download/botcito-update.json"
        );
        assert_eq!(
            Source::details_path(Channel::Main),
            "download/alpha/botcito-update.json"
        );
        assert_eq!(
            Source::GitHub
                .url(&Source::details_path(Channel::Main))
                .unwrap()
                .to_string(),
            "https://github.com/ejmarino/botcito/releases/download/alpha/botcito-update.json"
        );
        assert!(user_agent().starts_with("Botcito/"));
    }

    #[test]
    fn debug_sources() {
        assert_eq!(
            Source::debug("http://127.0.0.1:8123"),
            Some(Source::Local("http://127.0.0.1:8123/".into()))
        );
        assert_eq!(Source::debug("http://example.com:8123"), None);
        assert_eq!(Source::debug("github"), Some(Source::GitHub));
        assert_eq!(
            Source::debug("C:\\tmp\\rel"),
            Some(Source::Folder("C:\\tmp\\rel".into()))
        );
    }

    #[test]
    fn folder() {
        let dir = std::env::temp_dir().join(format!("botcito-src-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("latest")).unwrap();
        let text = details_json("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3, SHA);
        std::fs::write(dir.join("latest").join(DETAILS), &text).unwrap();
        let source = Source::Folder(dir.clone());
        let cancel = AtomicBool::new(false);
        let release = source.details(Channel::Release, &cancel).unwrap().unwrap();
        assert_eq!(release.tag, "v1.2.3");
        assert_eq!(source.details(Channel::Main, &cancel), Ok(None));
        let mut sink = |_: &[u8]| Ok(());
        assert!(source.get("../../x", 10, &mut sink, &cancel).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn local_server() {
        use crate::updates::http::test_server::{ok, serve, status};
        let text = details_json("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3, SHA);
        let base = serve(vec![
            status(302, "Location: /moved\r\n"),
            ok(text.as_bytes()),
            status(404, ""),
            ok(b"{not valid"),
        ]);
        let source = Source::debug(&base).unwrap();
        let cancel = AtomicBool::new(false);
        let found = source.details(Channel::Release, &cancel).unwrap().unwrap();
        assert_eq!(found.version.to_string(), "1.2.3");
        assert_eq!(source.details(Channel::Main, &cancel), Ok(None));
        assert!(source.details(Channel::Main, &cancel).is_err());
    }
}
