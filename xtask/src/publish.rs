//! What a build publishes next to its installer: `botcito-update.json`, and a
//! folder that looks like the releases on GitHub, for testing the updates.

use crate::version::Version;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::Path;

/// The tag of the main build.
pub const MAIN_TAG: &str = "alpha";

/// A tag or a file name: letters, digits, `.`, `_` and `-`, as Botcito accepts.
pub fn safe_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && name != "."
        && name != ".."
}

/// The size and SHA-256 (hex) of a file.
pub fn size_and_sha256(path: &Path) -> Result<(u64, String), String> {
    let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
    }
    Ok((size, hex(&hasher.finalize())))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `2026-12-18T14:03:11Z` from seconds since 1970.
pub fn utc_date(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

pub struct Info<'a> {
    pub version: &'a Version,
    pub tag: &'a str,
    pub commit: &'a str,
    pub date: &'a str,
    pub name: &'a str,
    pub size: u64,
    pub sha256: &'a str,
}

/// The text of `botcito-update.json`. No URLs: Botcito builds them itself.
pub fn details(info: &Info) -> Result<String, String> {
    if !safe_name(info.tag) {
        return Err(format!("not a valid tag: {}", info.tag));
    }
    if !(safe_name(info.name)
        && info.name.starts_with("botcito-setup-")
        && info.name.ends_with(".exe"))
    {
        return Err(format!("not a valid installer name: {}", info.name));
    }
    let hexish = |t: &str, len: usize| t.len() == len && t.bytes().all(|b| b.is_ascii_hexdigit());
    if !hexish(info.sha256, 64) || !(hexish(info.commit, 40) || info.commit.is_empty()) {
        return Err("the commit or the SHA-256 is not hex".into());
    }
    let channel = if info.tag == MAIN_TAG {
        "main"
    } else {
        "release"
    };
    Ok(format!(
        r#"{{
  "schema": 1,
  "version": "{}",
  "channel": "{channel}",
  "tag": "{}",
  "commit": "{}",
  "date": "{}",
  "installer": {{
    "name": "{}",
    "size": {},
    "sha256": "{}"
  }}
}}
"#,
        info.version, info.tag, info.commit, info.date, info.name, info.size, info.sha256
    ))
}

/// The installer's name: always the same for main, with the version for a tag.
pub fn installer_name(tag: &str, version: &Version) -> String {
    if tag == MAIN_TAG {
        "botcito-setup-latest.exe".into()
    } else {
        format!("botcito-setup-{version}.exe")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(utc_date(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_date(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_date(1_797_602_591), "2026-12-18T14:03:11Z");
    }

    #[test]
    fn names() {
        for good in ["alpha", "v1.2.3", "1.2.3-rc.1", "botcito-setup-latest.exe"] {
            assert!(safe_name(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "../x",
            "a/b",
            "a\\b",
            "https://x",
            "a b",
            "a?b",
        ] {
            assert!(!safe_name(bad), "{bad}");
        }
    }

    #[test]
    fn details_file() {
        let dir = std::env::temp_dir().join(format!("xtask-publish-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("setup.exe");
        fs::write(&file, b"abc").unwrap();
        let (size, sha) = size_and_sha256(&file).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(size, 3);
        assert_eq!(
            sha,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let version = Version::parse("1.2.4-alpha.0.5").unwrap();
        let name = installer_name(MAIN_TAG, &version);
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let info = Info {
            version: &version,
            tag: MAIN_TAG,
            commit,
            date: "2026-12-18T14:03:11Z",
            name: &name,
            size,
            sha256: &sha,
        };
        let text = details(&info).unwrap();
        assert!(text.contains(r#""version": "1.2.4-alpha.0.5""#));
        assert!(text.contains(r#""channel": "main""#));
        assert!(text.contains(r#""name": "botcito-setup-latest.exe""#));
        assert!(text.contains(r#""size": 3"#));
        assert!(!text.contains("http"), "no URLs");
        let bad = Info {
            name: "../evil.exe",
            ..info
        };
        assert!(details(&bad).is_err());
        let release = Version::parse("1.2.3").unwrap();
        assert_eq!(
            installer_name("v1.2.3", &release),
            "botcito-setup-1.2.3.exe"
        );
    }
}
