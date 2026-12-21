//! What the updates remember between runs, in
//! `%LOCALAPPDATA%\botcito\updates\state.json`, and when to check (design D3).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Seconds after start before the first check.
pub const STARTUP_DELAY_SECS: u64 = 20;
/// No check at startup when the last one is younger than this.
pub const STARTUP_MIN_GAP_SECS: u64 = 60 * 60;
/// Between checks while Botcito runs.
pub const DAILY_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// When the last check started, in seconds since 1970.
    pub last_check: Option<u64>,
    /// The version an installer was started for, until a run shows it.
    pub pending: Option<String>,
    /// The version that started it.
    #[serde(default)]
    pub pending_from: Option<String>,
}

/// `%LOCALAPPDATA%\botcito\updates`: downloads, the log and the state.
pub fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("botcito").join("updates")
}

impl State {
    pub fn load(dir: &Path) -> State {
        std::fs::read_to_string(dir.join("state.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        let result = std::fs::create_dir_all(dir).and_then(|()| {
            let json = serde_json::to_string_pretty(self).expect("state serializes");
            std::fs::write(dir.join("state.json"), json)
        });
        if let Err(e) = result {
            eprintln!("botcito: could not save the update state: {e}");
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether a check is due: at startup when the last one is an hour old,
/// later when it is a day old. A clock that went back counts as due.
pub fn due(last_check: Option<u64>, now: u64, at_startup: bool) -> bool {
    let gap = if at_startup {
        STARTUP_MIN_GAP_SECS
    } else {
        DAILY_SECS
    };
    match last_check {
        None => true,
        Some(last) if last > now => true,
        Some(last) => now - last >= gap,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule() {
        let t = 1_800_000_000;
        assert!(due(None, t, true));
        assert!(due(None, t, false));
        // At startup: not within the hour.
        assert!(!due(Some(t - 60), t, true));
        assert!(!due(Some(t - 3599), t, true));
        assert!(due(Some(t - 3600), t, true));
        // While running: once a day.
        assert!(!due(Some(t - 3600), t, false));
        assert!(!due(Some(t - DAILY_SECS + 1), t, false));
        assert!(due(Some(t - DAILY_SECS), t, false));
        // The clock went back.
        assert!(due(Some(t + 100), t, false));
    }

    #[test]
    fn saved_and_read() {
        let dir = std::env::temp_dir().join(format!("botcito-state-{}", std::process::id()));
        assert_eq!(State::load(&dir), State::default());
        let s = State {
            last_check: Some(5),
            pending: Some("1.2.4".into()),
            pending_from: Some("1.2.3".into()),
        };
        s.save(&dir);
        assert_eq!(State::load(&dir), s);
        std::fs::write(dir.join("state.json"), "garbage").unwrap();
        assert_eq!(State::load(&dir), State::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
