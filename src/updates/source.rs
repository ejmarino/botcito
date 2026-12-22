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

/// Why the details of a place can't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupError {
    Fetch(FetchError),
    /// The details are there, their signature file is not.
    Unsigned,
    /// The signature is not valid or not by a trusted key, or the signed
    /// file is not for the place it was read from. The text is for the log.
    NotVerified(String),
}

impl LookupError {
    /// A problem with the signature, not with the network.
    pub fn is_signature(&self) -> bool {
        matches!(self, LookupError::Unsigned | LookupError::NotVerified(_))
    }
}

/// Whether signed details are for the place they were read from: the main
/// build says `main` and `alpha`; the latest release says `release`, another
/// tag and a version without a pre-release part (design D3 step 3).
pub fn matches_place(channel: Channel, d: &Details) -> Result<(), String> {
    let ok = match channel {
        Channel::Main => d.channel == Channel::Main && d.tag == MAIN_TAG,
        Channel::Release => {
            d.channel == Channel::Release && d.tag != MAIN_TAG && d.version.pre.is_empty()
        }
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "read as {channel:?} but it says channel {:?}, tag {}, version {}",
            d.channel, d.tag, d.version
        ))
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

    /// The details of a channel, checked with the trusted keys: `None` when
    /// nothing is published there.
    pub fn details(
        &self,
        channel: Channel,
        cancel: &AtomicBool,
    ) -> Result<Option<Details>, LookupError> {
        self.details_with(channel, cancel, &super::signature::trusted())
    }

    /// The details of a channel, checked with `keys`: the signature over the
    /// bytes received first, then the fields, then the place (design D3).
    pub fn details_with(
        &self,
        channel: Channel,
        cancel: &AtomicBool,
        keys: &[String],
    ) -> Result<Option<Details>, LookupError> {
        let path = Source::details_path(channel);
        let Some(body) = self.read_small(&path, MAX_DETAILS, cancel)? else {
            return Ok(None);
        };
        let sig_path = format!("{path}.sig");
        let Some(sig) = self.read_small(&sig_path, super::keys::MAX_SIGNATURE, cancel)? else {
            return Err(LookupError::Unsigned);
        };
        super::sigcheck::verify(&body, &sig, keys)
            .map_err(|e| LookupError::NotVerified(e.to_string()))?;
        let details = parse_details(&body).ok_or_else(|| {
            LookupError::NotVerified("signed, but not a valid details file".into())
        })?;
        matches_place(channel, &details).map_err(LookupError::NotVerified)?;
        Ok(Some(details))
    }

    /// A small file: `None` when it is not there.
    fn read_small(
        &self,
        path: &str,
        max: u64,
        cancel: &AtomicBool,
    ) -> Result<Option<Vec<u8>>, LookupError> {
        let mut body = Vec::new();
        let got = self
            .get(
                path,
                max,
                &mut |b| {
                    body.extend_from_slice(b);
                    Ok(())
                },
                cancel,
            )
            .map_err(LookupError::Fetch)?;
        Ok(match got {
            Fetched::NotFound => None,
            Fetched::Body => Some(body),
        })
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
    use crate::updates::signature::tests::{sign, throwaway};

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
        let (pk, sk) = throwaway();
        let keys = vec![pk];
        let text = details_json("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3, SHA);
        std::fs::write(dir.join("latest").join(DETAILS), &text).unwrap();
        let source = Source::Folder(dir.clone());
        let cancel = AtomicBool::new(false);
        let look = |c| source.details_with(c, &cancel, &keys);
        // No signature file next to it (as v0.1.1).
        assert_eq!(look(Channel::Release), Err(LookupError::Unsigned));
        std::fs::write(
            dir.join("latest").join(format!("{DETAILS}.sig")),
            sign(text.as_bytes(), &sk),
        )
        .unwrap();
        let release = look(Channel::Release).unwrap().unwrap();
        assert_eq!(release.tag, "v1.2.3");
        assert_eq!(look(Channel::Main), Ok(None));
        let mut sink = |_: &[u8]| Ok(());
        assert!(source.get("../../x", 10, &mut sink, &cancel).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder release with `text` signed by `sk` under `<dir>/<sub>`.
    fn publish(dir: &std::path::Path, sub: &str, text: &str, sk: &minisign::SecretKey) {
        let at = dir.join(sub);
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join(DETAILS), text).unwrap();
        std::fs::write(at.join(format!("{DETAILS}.sig")), sign(text.as_bytes(), sk)).unwrap();
    }

    #[test]
    fn signatures() {
        let dir = std::env::temp_dir().join(format!("botcito-sig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (pk, sk) = throwaway();
        let (_, stranger) = throwaway();
        let keys = vec![pk];
        let source = Source::Folder(dir.clone());
        let cancel = AtomicBool::new(false);
        let look = |c| source.details_with(c, &cancel, &keys);
        let release = details_json("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3, SHA);
        let main = details_json(
            "1.2.4-alpha.0.5",
            "alpha",
            "botcito-setup-latest.exe",
            3,
            SHA,
        );
        let not_verified =
            |r: Result<Option<Details>, LookupError>| matches!(r, Err(LookupError::NotVerified(_)));

        // Good.
        publish(&dir, "latest", &release, &sk);
        publish(&dir, "alpha", &main, &sk);
        assert!(look(Channel::Release).unwrap().is_some());
        assert!(look(Channel::Main).unwrap().is_some());

        // One byte changed after signing: the installer's hash.
        let changed = release.replace(SHA, &SHA.replace('b', "c"));
        std::fs::write(dir.join("latest").join(DETAILS), &changed).unwrap();
        assert!(not_verified(look(Channel::Release)));

        // Signed by a key that is not trusted.
        publish(&dir, "latest", &release, &stranger);
        assert!(not_verified(look(Channel::Release)));

        // A signed main build served at the release address, and the reverse.
        publish(&dir, "latest", &main, &sk);
        assert!(not_verified(look(Channel::Release)));
        publish(&dir, "alpha", &release.replace("v1.2.3", "alpha"), &sk);
        assert!(not_verified(look(Channel::Main)));
        // A release that says "release" with a pre-release version.
        let rc = details_json(
            "1.3.0-rc.1",
            "v1.3.0-rc.1",
            "botcito-setup-1.3.0-rc.1.exe",
            3,
            SHA,
        );
        publish(&dir, "latest", &rc, &sk);
        assert!(not_verified(look(Channel::Release)));

        // Signed rubbish.
        publish(&dir, "latest", "{not json", &sk);
        assert!(not_verified(look(Channel::Release)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn local_server() {
        use crate::updates::http::test_server::{ok, serve, status};
        let (pk, sk) = throwaway();
        let keys = vec![pk];
        let text = details_json("1.2.3", "v1.2.3", "botcito-setup-1.2.3.exe", 3, SHA);
        let sig = sign(text.as_bytes(), &sk);
        let base = serve(vec![
            status(302, "Location: /moved\r\n"),
            ok(text.as_bytes()),
            // The signature goes through the same redirect rules.
            status(302, "Location: /moved.sig\r\n"),
            ok(sig.as_bytes()),
            status(404, ""),
            ok(text.as_bytes()),
            status(302, "Location: https://example.com/x.sig\r\n"),
        ]);
        let source = Source::debug(&base).unwrap();
        let cancel = AtomicBool::new(false);
        let found = source
            .details_with(Channel::Release, &cancel, &keys)
            .unwrap()
            .unwrap();
        assert_eq!(found.version.to_string(), "1.2.3");
        assert_eq!(source.details_with(Channel::Main, &cancel, &keys), Ok(None));
        assert!(matches!(
            source.details_with(Channel::Main, &cancel, &keys),
            Err(LookupError::Fetch(_))
        ));
    }
}
