//! User settings, persisted as JSON in `%APPDATA%/botcito/config.json`.

pub use pet_space::FlightRange;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::interactions::Saved;

/// Id of the interaction that is active at first.
pub const SLINGSHOT: &str = "slingshot";
/// Id of the other one that old settings know.
pub const CATCH_ME: &str = "catch-me";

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
    /// Keys to hold while pressing the assistant: with the left button the active
    /// interaction starts, with the right one the list opens.
    pub interaction_keys: Modifiers,
    /// Id of the plugin that the keys start.
    pub active_interaction: String,
    /// What the user chose for each plugin, by its id.
    pub interaction_settings: BTreeMap<String, Saved>,
    /// Where the assistant can go in any interaction. It keeps its old name.
    pub slingshot_range: FlightRange,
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
    pub updates: UpdateSettings,
}

/// Which builds Botcito looks for.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Follow {
    /// Main for a main build, releases for a release.
    #[default]
    Auto,
    Releases,
    Main,
}

/// Settings of the updates (see `src/updates`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UpdateSettings {
    pub follow: Follow,
    /// Look at startup and once a day.
    pub check_at_startup: bool,
    /// A version the user does not want to hear about.
    pub skipped: Option<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            follow: Follow::Auto,
            check_at_startup: true,
            skipped: None,
        }
    }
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

/// How the two modes were set before they were plugins.
#[derive(Debug, Deserialize)]
#[serde(default)]
struct OldModes {
    slingshot_keys: Modifiers,
    slingshot_return_home: bool,
    slingshot_trajectory: bool,
    catch_keys: Modifiers,
    stalked_speed: u32,
    catch_propulsion: Option<String>,
}

impl Default for OldModes {
    fn default() -> Self {
        let off = Modifiers::default();
        Self {
            slingshot_keys: Modifiers { ctrl: true, ..off },
            slingshot_return_home: true,
            slingshot_trajectory: true,
            catch_keys: Modifiers { alt: true, ..off },
            stalked_speed: 100,
            catch_propulsion: None,
        }
    }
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
            interaction_keys: Modifiers {
                ctrl: true,
                ..Default::default()
            },
            active_interaction: SLINGSHOT.to_string(),
            interaction_settings: BTreeMap::new(),
            slingshot_range: FlightRange::All,
            always_on_top: true,
            shadow: true,
            start_with_windows: false,
            language: crate::i18n::AUTO.to_string(),
            position: None,
            chat_size: None,
            theme: ThemePref::System,
            claude: ClaudeSettings::default(),
            updates: UpdateSettings::default(),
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

    /// Reads a settings file, also one from before the interactions were plugins.
    fn from_json(text: &str) -> Option<Self> {
        let file: Value = serde_json::from_str(text).ok()?;
        let mut cfg: Config = serde_json::from_str(text).ok()?;
        if file.get("interaction_keys").is_none() {
            let old = serde_json::from_str(text).unwrap_or_default();
            cfg.take_old_modes(&old, &file);
        }
        Some(cfg)
    }

    /// One set of keys instead of two, with the mode that had them as the active
    /// one: the slingshot first.
    fn take_old_modes(&mut self, old: &OldModes, file: &Value) {
        let mut catch_keys = old.catch_keys;
        if file.get("catch_keys").is_none() && file.get("stalked_clicks") == Some(&0.into()) {
            // The user had turned the mode off.
            catch_keys = Modifiers::default();
        }
        let propulsion = match &old.catch_propulsion {
            Some(p) => p,
            None if file.get("stalked_effect") == Some(&"bubbles".into()) => "bubbles",
            None => "gas",
        };
        if old.slingshot_keys.is_empty() && !catch_keys.is_empty() {
            self.interaction_keys = catch_keys;
            self.active_interaction = CATCH_ME.into();
        } else {
            self.interaction_keys = old.slingshot_keys;
            self.active_interaction = SLINGSHOT.into();
        }
        let saved = |values: &[(&str, Value)]| -> Saved {
            values
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect()
        };
        let slingshot = saved(&[
            ("return_home", old.slingshot_return_home.into()),
            ("trajectory", old.slingshot_trajectory.into()),
        ]);
        let catch_me = saved(&[
            ("speed", old.stalked_speed.clamp(25, 300).into()),
            ("propulsion", propulsion.into()),
        ]);
        self.interaction_settings = BTreeMap::from([
            (SLINGSHOT.to_string(), slingshot),
            (CATCH_ME.to_string(), catch_me),
        ]);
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

    const OFF: Modifiers = Modifiers {
        ctrl: false,
        alt: false,
        shift: false,
        meta: false,
    };
    const CTRL: Modifiers = Modifiers { ctrl: true, ..OFF };
    const ALT: Modifiers = Modifiers { alt: true, ..OFF };

    fn load(text: &str) -> Config {
        Config::from_json(text).unwrap()
    }

    /// The settings in use of both modes.
    fn modes(cfg: &Config) -> Vec<Value> {
        let value = |id: &str, key: &str| cfg.interaction_settings[id][key].clone();
        vec![
            value(SLINGSHOT, "return_home"),
            value(SLINGSHOT, "trajectory"),
            value(CATCH_ME, "speed"),
            value(CATCH_ME, "propulsion"),
        ]
    }

    #[test]
    fn update_settings_default_when_missing() {
        // A config.json from before the updates.
        let cfg = load(r#"{"language":"es","scale":1.0}"#);
        assert_eq!(cfg.updates, UpdateSettings::default());
        assert_eq!(cfg.updates.follow, Follow::Auto);
        assert!(cfg.updates.check_at_startup);
        assert_eq!(cfg.language, "es");
        let cfg = load(r#"{"updates":{"follow":"main"}}"#);
        assert_eq!(cfg.updates.follow, Follow::Main);
        assert!(cfg.updates.check_at_startup);
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(
            json.contains(r#""updates":{"follow":"main","check_at_startup":true,"skipped":null}"#)
        );
    }

    #[test]
    fn old_keys_become_one_set_with_its_mode_active() {
        // (slingshot's keys, the other's, the keys now, the active one now)
        for (sling, catch, keys, active) in [
            // The defaults.
            (r#"{"ctrl":true}"#, r#"{"alt":true}"#, CTRL, SLINGSHOT),
            // Other keys for the slingshot.
            (
                r#"{"shift":true,"alt":true}"#,
                r#"{"alt":true}"#,
                Modifiers { shift: true, ..ALT },
                SLINGSHOT,
            ),
            (r#"{"alt":true}"#, r#"{"alt":true}"#, ALT, SLINGSHOT),
            // The slingshot was off.
            ("{}", r#"{"alt":true}"#, ALT, CATCH_ME),
            // Only the slingshot, and neither.
            (r#"{"ctrl":true}"#, "{}", CTRL, SLINGSHOT),
            ("{}", "{}", OFF, SLINGSHOT),
        ] {
            let cfg = load(&format!(
                r#"{{"slingshot_keys":{sling},"catch_keys":{catch}}}"#
            ));
            assert_eq!(
                (cfg.interaction_keys, cfg.active_interaction.as_str()),
                (keys, active),
                "{sling} {catch}"
            );
        }
        // Nothing about the modes in the file: the old defaults.
        let cfg = load(r#"{"bundled_pet":"gesia"}"#);
        assert_eq!(cfg.interaction_keys, CTRL);
        assert_eq!(cfg.active_interaction, SLINGSHOT);
    }

    #[test]
    fn every_other_setting_of_the_modes_is_kept() {
        let cfg = load(
            r#"{"bundled_pet":"gesia","slingshot_keys":{"ctrl":true},"slingshot_return_home":false,
                "slingshot_range":"monitor","slingshot_trajectory":false,"catch_keys":{"alt":true},
                "stalked_speed":75,"catch_propulsion":"bubbles"}"#,
        );
        assert_eq!(
            modes(&cfg),
            [
                false.into(),
                false.into(),
                75.into(),
                Value::from("bubbles")
            ]
        );
        assert_eq!(cfg.slingshot_range, FlightRange::Monitor);
        assert_eq!(cfg.bundled_pet, "gesia");
        // Written once in the new way, and never converted again.
        let json = serde_json::to_string(&cfg).unwrap();
        for old in ["slingshot_keys", "catch_", "stalked_", "slingshot_return"] {
            assert!(!json.contains(old), "{old}");
        }
        assert_eq!(load(&json), cfg);
        let off = Config {
            interaction_keys: OFF,
            active_interaction: "somebody-elses".into(),
            ..cfg
        };
        assert_eq!(load(&serde_json::to_string(&off).unwrap()), off);
    }

    #[test]
    fn files_from_before_catch_me_are_understood() {
        let load = |extra: &str| load(&format!(r#"{{"slingshot_keys":{{}}{extra}}}"#));
        let of = |cfg: &Config| (cfg.interaction_keys, modes(cfg)[3].clone());
        let effect = |e: &str| Value::from(e);
        assert_eq!(of(&load("")), (ALT, effect("gas")));
        assert_eq!(
            of(&load(r#","stalked_clicks":10,"stalked_effect":"fire""#)),
            (ALT, effect("gas"))
        );
        assert_eq!(
            of(&load(r#","stalked_clicks":0,"stalked_effect":"bubbles""#)),
            (OFF, effect("bubbles"))
        );
        // The newer fields win over the older ones.
        let both = r#","stalked_clicks":0,"stalked_effect":"bubbles","catch_keys":{"shift":true},"catch_propulsion":"fire""#;
        let shift = Modifiers { shift: true, ..OFF };
        assert_eq!(of(&load(both)), (shift, effect("fire")));
        // A speed out of range was cut to it.
        assert_eq!(modes(&load(r#","stalked_speed":900"#))[2], Value::from(300));
    }

    #[test]
    fn held_keys_include_the_chosen_ones() {
        let both = Modifiers { alt: true, ..CTRL };
        assert!(both.holds(CTRL) && both.holds(both) && both.holds(OFF));
        assert!(!CTRL.holds(both) && !OFF.holds(ALT));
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
