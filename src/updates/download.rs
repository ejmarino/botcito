//! Downloading an installer and checking it before it is run (design D5).

use super::http::{FetchError, Fetched};
use super::source::{Details, MAX_INSTALLER, Source};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    Fetch(FetchError),
    /// The file is not there any more (the main build is being replaced).
    Gone,
    /// The size or the SHA-256 is not the published one.
    Mismatch,
    /// Writing the file failed.
    Disk(String),
}

/// The file a verified download ends in.
pub fn final_path(dir: &Path, details: &Details) -> PathBuf {
    dir.join(format!("botcito-setup-{}.exe", details.version))
}

/// Downloads the installer of `details` into `dir`, through `<name>.part`,
/// calling `progress` with the bytes so far. Returns the verified file.
pub fn download(
    source: &Source,
    details: &Details,
    dir: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, DownloadError> {
    let disk = |e: std::io::Error| DownloadError::Disk(e.to_string());
    fs::create_dir_all(dir).map_err(disk)?;
    let part = dir.join(format!("{}.part", details.name));
    let mut file = fs::File::create(&part).map_err(disk)?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let max = details.size.min(MAX_INSTALLER);
    let got = source.get(
        &Source::installer_path(details),
        max,
        &mut |bytes| {
            file.write_all(bytes)
                .map_err(|e| FetchError::Other(e.to_string()))?;
            hasher.update(bytes);
            done += bytes.len() as u64;
            progress(done);
            Ok(())
        },
        cancel,
    );
    let result = match got {
        Err(FetchError::TooBig) => Err(DownloadError::Mismatch),
        Err(e) => Err(DownloadError::Fetch(e)),
        Ok(Fetched::NotFound) => Err(DownloadError::Gone),
        Ok(Fetched::Body) => {
            let sha = hex(&hasher.finalize());
            if done == details.size && sha == details.sha256 {
                file.flush().map_err(disk)
            } else {
                Err(DownloadError::Mismatch)
            }
        }
    };
    drop(file);
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let to = final_path(dir, details);
    let _ = fs::remove_file(&to);
    fs::rename(&part, &to).map_err(|e| {
        let _ = fs::remove_file(&part);
        disk(e)
    })?;
    Ok(to)
}

/// Opens a downloaded installer so that nobody can write, rename or delete
/// it while the handle lives, and checks its size and SHA-256 from that
/// handle. `Err` says what was found.
pub fn open_verified(path: &Path, details: &Details) -> Result<fs::File, String> {
    use std::io::Read;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        options.share_mode(FILE_SHARE_READ);
    }
    let mut file = options.open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
    }
    let sha = hex(&hasher.finalize());
    if size == details.size && sha == details.sha256 {
        Ok(file)
    } else {
        Err(format!("{size} bytes {sha}"))
    }
}

/// Whether a file already downloaded is still the published one.
pub fn verified(path: &Path, details: &Details) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() as u64 == details.size && hex(&Sha256::digest(&bytes)) == details.sha256
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Removes partial downloads left by an earlier run.
pub fn remove_partials(dir: &Path) {
    remove_where(dir, |name| name.ends_with(".part"));
}

/// Removes every download: after an update that went well.
pub fn remove_installers(dir: &Path) {
    remove_where(dir, |name| {
        name.ends_with(".part") || (name.starts_with("botcito-setup-") && name.ends_with(".exe"))
    });
}

fn remove_where(dir: &Path, which: impl Fn(&str) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if which(&entry.file_name().to_string_lossy()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::source::{Channel, MAIN_TAG};
    use crate::updates::version::Version;

    fn details(body: &[u8]) -> Details {
        Details {
            version: Version::parse("1.2.4-alpha.0.5").unwrap(),
            channel: Channel::Main,
            tag: MAIN_TAG.into(),
            commit: String::new(),
            date: String::new(),
            name: "botcito-setup-latest.exe".into(),
            size: body.len() as u64,
            sha256: hex(&Sha256::digest(body)),
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("botcito-dl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// A folder source with `body` as the main build.
    fn folder(name: &str, body: &[u8]) -> (Source, PathBuf) {
        let root = temp(name);
        fs::create_dir_all(root.join(MAIN_TAG)).unwrap();
        fs::write(root.join(MAIN_TAG).join("botcito-setup-latest.exe"), body).unwrap();
        (Source::Folder(root.clone()), root)
    }

    #[test]
    fn good_file() {
        let body = vec![5u8; 200_000];
        let (source, root) = folder("good", &body);
        let dir = root.join("downloads");
        let mut seen = Vec::new();
        let cancel = AtomicBool::new(false);
        let file = download(
            &source,
            &details(&body),
            &dir,
            &mut |n| seen.push(n),
            &cancel,
        )
        .unwrap();
        assert_eq!(file, dir.join("botcito-setup-1.2.4-alpha.0.5.exe"));
        assert_eq!(fs::read(&file).unwrap(), body);
        assert_eq!(seen.last(), Some(&200_000));
        assert!(seen.len() > 1, "progress in steps");
        assert!(verified(&file, &details(&body)));
        assert!(!dir.join("botcito-setup-latest.exe.part").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn wrong_files_are_deleted() {
        let body = b"the real one".to_vec();
        let cancel = AtomicBool::new(false);
        // Another file with the same size.
        let (source, root) = folder("hash", b"the fake one");
        let dir = root.join("downloads");
        let r = download(&source, &details(&body), &dir, &mut |_| {}, &cancel);
        assert_eq!(r, Err(DownloadError::Mismatch));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing left");
        // Longer than published.
        let (source, root2) = folder("long", b"the real one, and more");
        let r = download(
            &source,
            &details(&body),
            &root2.join("d"),
            &mut |_| {},
            &cancel,
        );
        assert_eq!(r, Err(DownloadError::Mismatch));
        // Shorter.
        let (source, root3) = folder("short", b"the real");
        let r = download(
            &source,
            &details(&body),
            &root3.join("d"),
            &mut |_| {},
            &cancel,
        );
        assert_eq!(r, Err(DownloadError::Mismatch));
        // Not there.
        let (source, root4) = folder("gone", b"x");
        fs::remove_file(root4.join(MAIN_TAG).join("botcito-setup-latest.exe")).unwrap();
        let r = download(
            &source,
            &details(&body),
            &root4.join("d"),
            &mut |_| {},
            &cancel,
        );
        assert_eq!(r, Err(DownloadError::Gone));
        for r in [root, root2, root3, root4] {
            fs::remove_dir_all(r).unwrap();
        }
    }

    #[test]
    fn cancel_removes_the_part() {
        let body = vec![1u8; 300_000];
        let (source, root) = folder("cancel", &body);
        let dir = root.join("d");
        let cancel = AtomicBool::new(false);
        let r = download(
            &source,
            &details(&body),
            &dir,
            &mut |_| cancel.store(true, std::sync::atomic::Ordering::Relaxed),
            &cancel,
        );
        assert_eq!(r, Err(DownloadError::Fetch(FetchError::Canceled)));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn from_a_server() {
        use crate::updates::http::test_server::{ok, serve, status};
        let body = vec![9u8; 100_000];
        let base = serve(vec![
            status(302, "Location: /asset\r\n"),
            ok(&body),
            ok(&[8u8; 100_000]),
        ]);
        let source = Source::Local(format!("{base}/"));
        let root = temp("server");
        let cancel = AtomicBool::new(false);
        let file = download(&source, &details(&body), &root, &mut |_| {}, &cancel).unwrap();
        assert_eq!(fs::read(file).unwrap(), body);
        let r = download(&source, &details(&body), &root, &mut |_| {}, &cancel);
        assert_eq!(r, Err(DownloadError::Mismatch));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cleaning() {
        let dir = temp("clean");
        fs::create_dir_all(&dir).unwrap();
        for f in [
            "a.exe.part",
            "botcito-setup-1.2.3.exe",
            "install.log",
            "state.json",
        ] {
            fs::write(dir.join(f), b"x").unwrap();
        }
        remove_partials(&dir);
        assert!(!dir.join("a.exe.part").exists());
        assert!(dir.join("botcito-setup-1.2.3.exe").exists());
        remove_installers(&dir);
        assert!(!dir.join("botcito-setup-1.2.3.exe").exists());
        assert!(dir.join("install.log").exists() && dir.join("state.json").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The file is hashed from a handle that keeps others from changing it,
    /// and the program still starts while that handle is open.
    #[cfg(windows)]
    #[test]
    fn locked_while_starting() {
        let dir = temp("locked");
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("botcito-setup-1.2.3.exe");
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        fs::copy(Path::new(&system).join("System32").join("cmd.exe"), &exe).unwrap();
        let body = fs::read(&exe).unwrap();
        let d = details(&body);

        let locked = open_verified(&exe, &d).unwrap();
        // Nobody can write, rename or delete it now.
        assert!(fs::OpenOptions::new().write(true).open(&exe).is_err());
        assert!(fs::rename(&exe, dir.join("other.exe")).is_err());
        assert!(fs::remove_file(&exe).is_err());
        // But it can be started.
        let status = std::process::Command::new(&exe)
            .args(["/c", "exit", "7"])
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(7));
        drop(locked);

        // Swapped after the download: refused.
        fs::write(&exe, b"something else").unwrap();
        let found = open_verified(&exe, &d).unwrap_err();
        assert!(found.starts_with("14 bytes "), "{found}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
