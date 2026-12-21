//! Starting the installer, and what the next run finds (design D5).

use super::version::Version;
use std::path::Path;

/// The installer asks nothing, can't be canceled, shows its progress, writes
/// a log, and starts Botcito again when it ends (`/RELAUNCH`, see
/// `installer/botcito.iss`).
pub fn arguments(log: &Path) -> Vec<String> {
    vec![
        "/SILENT".into(),
        "/SUPPRESSMSGBOXES".into(),
        "/NOCANCEL".into(),
        "/NORESTART".into(),
        "/RELAUNCH".into(),
        format!("/LOG={}", log.display()),
    ]
}

/// Starts the installer apart from Botcito, so it keeps running when
/// Botcito quits.
pub fn start(installer: &Path, log: &Path) -> std::io::Result<()> {
    let mut command = std::process::Command::new(installer);
    command.args(arguments(log));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        // Out of a job Botcito may be in (a terminal's), when allowed.
        command.creation_flags(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB);
        if command.spawn().is_ok() {
            return Ok(());
        }
        command.creation_flags(DETACHED_PROCESS);
    }
    command.spawn().map(|_| ())
}

/// What a start finds about an update started before.
#[derive(Debug, PartialEq, Eq)]
pub enum Pending {
    None,
    /// It worked: the downloads can go.
    Done,
    /// The running version is still older: it did not finish.
    Failed(String),
}

/// `saved` is the version installed, `from` the one that started it. The
/// update did not finish when Botcito still runs the version it started from.
pub fn pending(saved: Option<&str>, from: Option<&str>, running: &Version) -> Pending {
    let Some(to) = saved.and_then(Version::parse) else {
        return Pending::None;
    };
    match from.and_then(Version::parse) {
        Some(from) if from == *running && to != *running => Pending::Failed(to.to_string()),
        _ => Pending::Done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_arguments() {
        let a = arguments(Path::new("C:\\x\\install.log"));
        assert!(a.contains(&"/SILENT".to_string()));
        assert!(a.contains(&"/RELAUNCH".to_string()));
        assert!(a.contains(&"/LOG=C:\\x\\install.log".to_string()));
        assert!(
            !a.iter().any(|x| x == "/VERYSILENT"),
            "the progress is seen"
        );
    }

    #[test]
    fn next_start() {
        let v = |t| Version::parse(t).unwrap();
        assert_eq!(pending(None, None, &v("1.2.3")), Pending::None);
        // Updated.
        assert_eq!(
            pending(Some("1.2.4"), Some("1.2.3"), &v("1.2.4")),
            Pending::Done
        );
        // Still the old one.
        assert_eq!(
            pending(Some("1.2.4"), Some("1.2.3"), &v("1.2.3")),
            Pending::Failed("1.2.4".into())
        );
        // An older release installed on purpose, and failed.
        assert_eq!(
            pending(
                Some("1.2.3"),
                Some("1.2.4-alpha.0.5"),
                &v("1.2.4-alpha.0.5")
            ),
            Pending::Failed("1.2.3".into())
        );
        assert_eq!(
            pending(Some("1.2.3"), Some("1.2.4-alpha.0.5"), &v("1.2.3")),
            Pending::Done
        );
        // Something else was installed meanwhile.
        assert_eq!(
            pending(Some("1.2.4"), Some("1.2.3"), &v("1.2.5")),
            Pending::Done
        );
    }
}
