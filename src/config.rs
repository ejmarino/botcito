//! User settings, persisted as JSON in `%APPDATA%/botcito/config.json`.

pub use pet_space::FlightRange;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MIN_SCALE: f32 = 0.3;
pub const MAX_SCALE: f32 = 2.0;
pub const MIN_SLEEP_MINUTES: u64 = 1;
pub const MAX_SLEEP_MINUTES: u64 = 120;
pub const MIN_BLINK_SECS: u64 = 1;
pub const MAX_BLINK_SECS: u64 = 60;
/// Choices for waking up on its own, in minutes; 0 means off.
pub const AUTO_WAKE_CHOICES: &[u32] = &[0, 5, 10, 15, 20, 30, 45, 60];
/// Choices for the drag animation speed limit; 0 means unlimited.
pub const DRAG_FPS_CHOICES: &[u32] = &[4, 6, 8, 10, 12, 15, 20, 24, 30, 0];

/// A set of modifier keys. Empty = feature disabled.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows key.
    pub meta: bool,
}

impl Modifiers {
    /// Whether `new` repeats a combination that another mode uses.
    pub fn taken(new: Modifiers, other: Modifiers) -> bool {
        !new.is_empty() && new == other
    }

    /// Whether these held keys include all of `keys`.
    pub fn holds(&self, keys: Modifiers) -> bool {
        (!keys.ctrl || self.ctrl)
            && (!keys.alt || self.alt)
            && (!keys.shift || self.shift)
            && (!keys.meta || self.meta)
    }

    pub fn is_empty(&self) -> bool {
        !(self.ctrl || self.alt || self.shift || self.meta)
    }
}

/// What pushes the pet in "Catch me if you can".
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Thruster {
    /// Short jets like a satellite's, drifting in between.
    #[default]
    Gas,
    /// A continuous push, drawn as a flame...
    Fire,
    /// ...or as bubbles.
    Bubbles,
}

pub const MIN_STALKED_SPEED: u32 = 25;
pub const MAX_STALKED_SPEED: u32 = 300;

/// Colour theme of the windows.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    /// Follow Windows' app mode, live.
    #[default]
    System,
    Light,
    Dark,
}

/// How the pet behaves while it is not being dragged.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IdleMode {
    /// Stays put (the original behaviour).
    #[default]
    Still,
    /// Bobs up and down slowly, as if hovering in the air.
    Floating,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Folder containing a codex-pet (`pet.json` + spritesheet). `None` = use `bundled_pet`.
    pub pet_dir: Option<PathBuf>,
    /// Id of the bundled pet used when `pet_dir` is `None` (e.g. `"otto"`, `"gesia"`).
    pub bundled_pet: String,
    /// The user's folder of assistants. `None` is `%USERPROFILE%\.codex\pets`.
    pub assistants_dir: Option<PathBuf>,
    /// Pet size relative to the native 192x208 cell.
    pub scale: f32,
    /// Seconds without interaction before the pet falls asleep.
    pub sleep_after_secs: u64,
    /// Average seconds between blinks (actual interval is random, 0.5x to 1.5x).
    pub blink_every_secs: u64,
    /// Follow the mouse with the look poses (codex-pet v2 pets only).
    pub gaze_follow: bool,
    /// Minutes asleep before waking up on its own (random 0.75x to 1.25x); 0 = off.
    pub auto_wake_minutes: u32,
    /// Max frames per second of the running animation while dragging; 0 = unlimited.
    pub drag_max_fps: u32,
    pub idle_mode: IdleMode,
    /// Keys that must be held while pressing the pet to aim the slingshot.
    pub slingshot_keys: Modifiers,
    /// After a slingshot launch, walk back to where it was (true) or stay where it landed.
    pub slingshot_return_home: bool,
    /// Where a thrown or escaping pet can go.
    pub slingshot_range: FlightRange,
    /// Show the dotted trajectory preview while aiming.
    pub slingshot_trajectory: bool,
    /// Keys that must be held while pressing the pet to start "Catch me if you
    /// can". Never the same as `slingshot_keys` (unless both are empty).
    pub catch_keys: Modifiers,
    /// Escape speed in "Catch me if you can", percent of the default.
    pub stalked_speed: u32,
    /// A new name on purpose: the old `stalked_effect` had no gas, and an older
    /// Botcito would reject the whole file over an unknown value.
    pub catch_propulsion: Thruster,
    pub always_on_top: bool,
    pub shadow: bool,
    pub start_with_windows: bool,
    /// `"auto"` or a language code from `locales/`.
    pub language: String,
    /// Where the user left the pet (window top-left, physical screen pixels).
    /// `None` follows the default place. Kept while its monitor is missing.
    pub position: Option<[i32; 2]>,
    /// Size of the chat panel (logical pixels), remembered after a resize.
    pub chat_size: Option<[f32; 2]>,
    pub theme: ThemePref,
    pub claude: ClaudeSettings,
}

/// How the chat pays for Claude.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeMode {
    /// The user's own Claude Code sign-in (their Claude plan).
    #[default]
    Plan,
    /// An Anthropic Console key kept in Windows Credential Manager.
    ApiKey,
}

/// Settings of the Claude chat. Never holds a key or any credential.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ClaudeSettings {
    pub mode: ClaudeMode,
    /// Path to `claude.exe` chosen by the user; `None` = find it on PATH.
    pub path: Option<PathBuf>,
    /// Model alias or id for new sessions; `None` = Claude Code's default.
    pub default_model: Option<String>,
    /// Permission mode for new sessions; `None` = ask before edits.
    pub default_permission_mode: Option<String>,
    /// Working folder of the latest session.
    pub last_folder: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pet_dir: None,
            bundled_pet: crate::pet::DEFAULT_BUNDLED.to_string(),
            assistants_dir: None,
            scale: 0.7,
            sleep_after_secs: 120,
            blink_every_secs: 5,
            gaze_follow: true,
            auto_wake_minutes: 15,
            drag_max_fps: 12,
            idle_mode: IdleMode::Still,
            slingshot_keys: Modifiers {
                ctrl: true,
                ..Default::default()
            },
            slingshot_return_home: true,
            slingshot_range: FlightRange::All,
            slingshot_trajectory: true,
            catch_keys: Modifiers {
                alt: true,
                ..Default::default()
            },
            stalked_speed: 100,
            catch_propulsion: Thruster::Gas,
            always_on_top: true,
            shadow: true,
            start_with_windows: false,
            language: crate::i18n::AUTO.to_string(),
            position: None,
            chat_size: None,
            theme: ThemePref::System,
            claude: ClaudeSettings::default(),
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

    /// Reads a settings file, also one from before "Catch me if you can".
    fn from_json(text: &str) -> Option<Self> {
        let file: serde_json::Value = serde_json::from_str(text).ok()?;
        let mut cfg: Config = serde_json::from_str(text).ok()?;
        if file.get("catch_keys").is_none() && file.get("stalked_clicks") == Some(&0.into()) {
            // The user had turned the mode off.
            cfg.catch_keys = Modifiers::default();
        }
        if file.get("catch_propulsion").is_none()
            && file.get("stalked_effect") == Some(&"bubbles".into())
        {
            cfg.catch_propulsion = Thruster::Bubbles;
        }
        if cfg.catch_keys == cfg.slingshot_keys {
            // The slingshot keeps the keys.
            cfg.catch_keys = Modifiers::default();
        }
        Some(cfg)
    }

    pub fn load() -> Self {
        let mut cfg = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| Self::from_json(&s))
            .unwrap_or_default();
        cfg.scale = cfg.scale.clamp(MIN_SCALE, MAX_SCALE);
        cfg.sleep_after_secs = cfg
            .sleep_after_secs
            .clamp(MIN_SLEEP_MINUTES * 60, MAX_SLEEP_MINUTES * 60);
        cfg.stalked_speed = cfg
            .stalked_speed
            .clamp(MIN_STALKED_SPEED, MAX_STALKED_SPEED);
        cfg.blink_every_secs = cfg.blink_every_secs.clamp(MIN_BLINK_SECS, MAX_BLINK_SECS);
        if !DRAG_FPS_CHOICES.contains(&cfg.drag_max_fps) {
            cfg.drag_max_fps = Config::default().drag_max_fps;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_without_claude_section_loads_with_defaults() {
        let old = r#"{"bundled_pet":"otto","scale":0.7,"language":"auto","theme":"dark"}"#;
        let cfg: Config = serde_json::from_str(old).unwrap();
        assert_eq!(cfg.claude, ClaudeSettings::default());
        assert_eq!(cfg.claude.mode, ClaudeMode::Plan);
        assert_eq!(cfg.theme, ThemePref::Dark);
    }

    #[test]
    fn old_config_gets_gaze_on_and_auto_wake_every_15_minutes() {
        let old = r#"{"bundled_pet":"otto","sleep_after_secs":120}"#;
        let cfg: Config = serde_json::from_str(old).unwrap();
        assert!(cfg.gaze_follow);
        assert_eq!(cfg.auto_wake_minutes, 15);
        assert!(AUTO_WAKE_CHOICES.contains(&cfg.auto_wake_minutes));
    }

    #[test]
    fn old_files_select_the_same_assistant() {
        let load = |text: &str| Config::from_json(text).unwrap();
        let bundled = load(r#"{"bundled_pet":"gesia","scale":0.5}"#);
        assert_eq!(
            (bundled.bundled_pet.as_str(), &bundled.pet_dir),
            ("gesia", &None)
        );
        assert_eq!(bundled.assistants_dir, None);
        let folder = load(r#"{"pet_dir":"D:\\pets\\mine","bundled_pet":"otto"}"#);
        assert_eq!(folder.pet_dir, Some(PathBuf::from("D:\\pets\\mine")));
        let cfg = Config {
            assistants_dir: Some("D:\\pets".into()),
            ..folder
        };
        assert_eq!(load(&serde_json::to_string(&cfg).unwrap()), cfg);
    }

    #[test]
    fn slingshot_range_defaults_to_all_monitors_and_round_trips() {
        let old = r#"{"bundled_pet":"gesia","scale":0.5,"position":[-900,40]}"#;
        let cfg: Config = serde_json::from_str(old).unwrap();
        assert_eq!(cfg.slingshot_range, FlightRange::All);
        assert_eq!(cfg.bundled_pet, "gesia");
        assert_eq!(cfg.scale, 0.5);
        assert_eq!(cfg.position, Some([-900, 40]));
        for (range, text) in [(FlightRange::All, "all"), (FlightRange::Monitor, "monitor")] {
            let cfg = Config {
                slingshot_range: range,
                ..Default::default()
            };
            let json = serde_json::to_string(&cfg).unwrap();
            assert!(json.contains(&format!(r#""slingshot_range":"{text}""#)));
            let back: Config = serde_json::from_str(&json).unwrap();
            assert_eq!(back, cfg);
        }
    }

    #[test]
    fn files_from_before_catch_me_load_with_the_new_trigger() {
        let load = |extra: &str| {
            let text = format!(r#"{{"bundled_pet":"gesia","stalked_speed":75{extra}}}"#);
            let cfg = Config::from_json(&text).unwrap();
            assert_eq!((cfg.bundled_pet.as_str(), cfg.stalked_speed), ("gesia", 75));
            (cfg.catch_keys, cfg.catch_propulsion)
        };
        let alt = Config::default().catch_keys;
        assert!(alt.alt && !alt.ctrl && !alt.shift && !alt.meta);
        let off = Modifiers::default();
        assert_eq!(load(""), (alt, Thruster::Gas));
        assert_eq!(
            load(r#","stalked_clicks":10,"stalked_effect":"fire""#),
            (alt, Thruster::Gas)
        );
        assert_eq!(
            load(r#","stalked_clicks":0,"stalked_effect":"bubbles""#),
            (off, Thruster::Bubbles)
        );
        // The new fields win over the old ones.
        let shift = Modifiers { shift: true, ..off };
        assert_eq!(
            load(
                r#","stalked_clicks":0,"stalked_effect":"bubbles","catch_keys":{"shift":true},"catch_propulsion":"fire""#
            ),
            (shift, Thruster::Fire)
        );
        let cfg = Config::default();
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(!json.contains("stalked_clicks") && !json.contains("stalked_effect"));
        assert_eq!(Config::from_json(&json), Some(cfg));
    }

    #[test]
    fn the_slingshot_keeps_keys_set_for_both() {
        for file in [
            r#"{"slingshot_keys":{"alt":true},"catch_keys":{"alt":true}}"#,
            // An old file: Alt is the mode's default.
            r#"{"slingshot_keys":{"alt":true},"stalked_clicks":10}"#,
        ] {
            let cfg = Config::from_json(file).unwrap();
            assert!(cfg.slingshot_keys.alt, "{file}");
            assert!(cfg.catch_keys.is_empty(), "{file}");
        }
        // Both off is fine.
        let cfg = Config::from_json(r#"{"slingshot_keys":{},"catch_keys":{}}"#).unwrap();
        assert!(cfg.slingshot_keys.is_empty() && cfg.catch_keys.is_empty());
    }

    #[test]
    fn a_combination_in_use_is_taken() {
        let alt = Config::default().catch_keys;
        let ctrl_alt = Modifiers { ctrl: true, ..alt };
        assert!(Modifiers::taken(alt, alt));
        assert!(!Modifiers::taken(ctrl_alt, alt));
        // Turning both off is allowed.
        assert!(!Modifiers::taken(
            Modifiers::default(),
            Modifiers::default()
        ));
    }

    #[test]
    fn claude_section_round_trips() {
        let mut cfg = Config::default();
        cfg.claude.mode = ClaudeMode::ApiKey;
        cfg.claude.last_folder = Some(PathBuf::from("C:\\work"));
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains(r#""mode":"api_key""#));
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.claude, cfg.claude);
    }
}
