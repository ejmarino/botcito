//! User settings, persisted as JSON in `%APPDATA%/botcito/config.json`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MIN_SCALE: f32 = 0.3;
pub const MAX_SCALE: f32 = 2.0;
pub const MIN_SLEEP_MINUTES: u64 = 1;
pub const MAX_SLEEP_MINUTES: u64 = 120;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Folder containing a codex-pet (`pet.json` + spritesheet). `None` = bundled Otto.
    pub pet_dir: Option<PathBuf>,
    /// Pet size relative to the native 192x208 cell.
    pub scale: f32,
    /// Seconds without interaction before the pet falls asleep.
    pub sleep_after_secs: u64,
    pub always_on_top: bool,
    pub shadow: bool,
    pub start_with_windows: bool,
    /// `"auto"` or a language code from `locales/`.
    pub language: String,
    /// Last window position (physical screen pixels, top-left).
    pub position: Option<[i32; 2]>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pet_dir: None,
            scale: 0.7,
            sleep_after_secs: 120,
            always_on_top: true,
            shadow: true,
            start_with_windows: false,
            language: crate::i18n::AUTO.to_string(),
            position: None,
        }
    }
}

impl Config {
    pub fn dir() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("botcito")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.json")
    }

    pub fn load() -> Self {
        let mut cfg: Config = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        cfg.scale = cfg.scale.clamp(MIN_SCALE, MAX_SCALE);
        cfg.sleep_after_secs = cfg
            .sleep_after_secs
            .clamp(MIN_SLEEP_MINUTES * 60, MAX_SLEEP_MINUTES * 60);
        cfg
    }

    pub fn save(&self) {
        let result = std::fs::create_dir_all(Self::dir()).and_then(|_| {
            let json = serde_json::to_string_pretty(self).expect("config serializes");
            std::fs::write(Self::path(), json)
        });
        if let Err(e) = result {
            eprintln!("botcito: failed to save config: {e}");
        }
    }
}
