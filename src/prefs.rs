//! The settings that Options has for all assistants and that one assistant can
//! set for itself in its `animations.json`. See design D14 of
//! `openspec/changes/assistants-tab`.

use crate::config::{
    AUTO_WAKE_CHOICES, Config, DRAG_FPS_CHOICES, IdleMode, MAX_BLINK_SECS, MAX_SCALE,
    MAX_SLEEP_MINUTES, MIN_BLINK_SECS, MIN_SCALE, MIN_SLEEP_MINUTES,
};
use crate::i18n::Message;
use crate::problems::Which;
use serde_json::Value;

/// The values in use. Everything that shows or moves the assistant reads them
/// from here and not from the saved settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prefs {
    pub scale: f32,
    pub sleep_after_secs: u64,
    pub auto_wake_minutes: u32,
    pub gaze_follow: bool,
    pub blink_every_secs: u64,
    pub idle_mode: IdleMode,
    pub drag_max_fps: u32,
    pub shadow: bool,
}

impl From<&Config> for Prefs {
    fn from(c: &Config) -> Self {
        Prefs {
            scale: c.scale,
            sleep_after_secs: c.sleep_after_secs,
            auto_wake_minutes: c.auto_wake_minutes,
            gaze_follow: c.gaze_follow,
            blink_every_secs: c.blink_every_secs,
            idle_mode: c.idle_mode,
            drag_max_fps: c.drag_max_fps,
            shadow: c.shadow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Size,
    SleepAfter,
    AutoWake,
    FollowMouse,
    BlinkEvery,
    IdleMode,
    DragMaxFps,
    Shadow,
}

fn percent(scale: f32) -> u64 {
    (scale * 100.).round() as u64
}

impl Setting {
    pub const ALL: [Setting; 8] = [
        Setting::Size,
        Setting::SleepAfter,
        Setting::AutoWake,
        Setting::FollowMouse,
        Setting::BlinkEvery,
        Setting::IdleMode,
        Setting::DragMaxFps,
        Setting::Shadow,
    ];

    /// Name in `animations.json`.
    pub fn name(self) -> &'static str {
        match self {
            Setting::Size => "size",
            Setting::SleepAfter => "sleep_after_minutes",
            Setting::AutoWake => "auto_wake_minutes",
            Setting::FollowMouse => "follow_mouse",
            Setting::BlinkEvery => "blink_every_seconds",
            Setting::IdleMode => "idle_mode",
            Setting::DragMaxFps => "drag_max_fps",
            Setting::Shadow => "shadow",
        }
    }

    pub fn from_name(name: &str) -> Option<Setting> {
        Setting::ALL.into_iter().find(|s| s.name() == name)
    }

    /// Name in Options.
    pub fn label(self) -> Message {
        Message::new(match self {
            Setting::Size => "options.size",
            Setting::SleepAfter => "options.sleep_after",
            Setting::AutoWake => "options.auto_wake",
            Setting::FollowMouse => "options.gaze_follow",
            Setting::BlinkEvery => "options.blink_every",
            Setting::IdleMode => "options.idle_mode",
            Setting::DragMaxFps => "options.drag_max_fps",
            Setting::Shadow => "options.shadow",
        })
    }

    /// The values it takes, in words.
    pub fn values(self) -> Message {
        let range = |key, min: u64, max: u64| Message::new(key).arg("min", min).arg("max", max);
        let choices = |key, list: &[u32]| {
            let list: Vec<String> = list
                .iter()
                .filter(|n| **n != 0)
                .map(|n| n.to_string())
                .collect();
            Message::new(key).arg("list", list.join(", "))
        };
        match self {
            Setting::Size => range("settings.percent", percent(MIN_SCALE), percent(MAX_SCALE)),
            Setting::SleepAfter => range("settings.minutes", MIN_SLEEP_MINUTES, MAX_SLEEP_MINUTES),
            Setting::AutoWake => choices("settings.auto_wake", AUTO_WAKE_CHOICES),
            Setting::BlinkEvery => range("settings.seconds", MIN_BLINK_SECS, MAX_BLINK_SECS),
            Setting::IdleMode => Message::new("settings.idle_mode"),
            Setting::DragMaxFps => choices("settings.drag_max_fps", DRAG_FPS_CHOICES),
            Setting::FollowMouse | Setting::Shadow => Message::new("settings.yes_no"),
        }
    }

    /// Puts `value` in `prefs`. `None`, with nothing changed, if it is not one
    /// of the values that Options allows.
    fn set(self, value: &Value, prefs: &mut Prefs) -> Option<()> {
        let within = |min: u64, max: u64| value.as_u64().filter(|n| (min..=max).contains(n));
        let one_of = |list: &[u32]| {
            let n = u32::try_from(value.as_u64()?).ok()?;
            list.contains(&n).then_some(n)
        };
        match self {
            Setting::Size => {
                prefs.scale = within(percent(MIN_SCALE), percent(MAX_SCALE))? as f32 / 100.
            }
            Setting::SleepAfter => {
                prefs.sleep_after_secs = within(MIN_SLEEP_MINUTES, MAX_SLEEP_MINUTES)? * 60
            }
            Setting::AutoWake => prefs.auto_wake_minutes = one_of(AUTO_WAKE_CHOICES)?,
            Setting::FollowMouse => prefs.gaze_follow = value.as_bool()?,
            Setting::BlinkEvery => prefs.blink_every_secs = within(MIN_BLINK_SECS, MAX_BLINK_SECS)?,
            Setting::IdleMode => {
                prefs.idle_mode = match value.as_str()? {
                    "still" => IdleMode::Still,
                    "floating" => IdleMode::Floating,
                    _ => return None,
                }
            }
            Setting::DragMaxFps => prefs.drag_max_fps = one_of(DRAG_FPS_CHOICES)?,
            Setting::Shadow => prefs.shadow = value.as_bool()?,
        }
        Some(())
    }
}

/// The settings that the files of an assistant say, and which file says each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnSettings([Option<(Which, Value)>; Setting::ALL.len()]);

impl OwnSettings {
    /// Takes the value of a file, over the one of a previous file. Returns
    /// false, and leaves what there was, if the value is wrong.
    pub fn set(&mut self, setting: Setting, file: Which, value: &Value) -> bool {
        let mut scratch = Prefs::from(&Config::default());
        let ok = setting.set(value, &mut scratch).is_some();
        if ok {
            self.0[setting as usize] = Some((file, value.clone()));
        }
        ok
    }

    pub fn value(&self, setting: Setting) -> Option<&Value> {
        self.0[setting as usize].as_ref().map(|(_, v)| v)
    }

    /// The file that says it; `None` when the value is the one of Options.
    pub fn source(&self, setting: Setting) -> Option<Which> {
        self.0[setting as usize].as_ref().map(|(file, _)| *file)
    }

    /// The values in use: these ones, and the `general` ones for the rest.
    pub fn over(&self, general: Prefs) -> Prefs {
        let mut prefs = general;
        for setting in Setting::ALL {
            if let Some(value) = self.value(setting) {
                setting.set(value, &mut prefs);
            }
        }
        prefs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_setting_has_the_limits_of_options() {
        let cases = [
            (
                Setting::Size,
                json!([30, 85, 200]),
                json!([29, 201, 70.5, -1, "70", true]),
            ),
            (Setting::SleepAfter, json!([1, 120]), json!([0, 121, 1.5])),
            (
                Setting::AutoWake,
                json!([0, 5, 60]),
                json!([1, 61, -5, 4294967296u64]),
            ),
            (
                Setting::FollowMouse,
                json!([true, false]),
                json!([0, "true"]),
            ),
            (Setting::BlinkEvery, json!([1, 60]), json!([0, 61])),
            (
                Setting::IdleMode,
                json!(["still", "floating"]),
                json!(["Still", 1]),
            ),
            (Setting::DragMaxFps, json!([4, 30, 0]), json!([5, 60])),
            (Setting::Shadow, json!([true, false]), json!([[], {}])),
        ];
        assert_eq!(cases.len(), Setting::ALL.len());
        for (setting, good, bad) in cases {
            let mut own = OwnSettings::default();
            for v in good.as_array().unwrap() {
                assert!(own.set(setting, Which::User, v), "{setting:?} {v}");
                assert_eq!(own.value(setting), Some(v));
            }
            let before = own.clone();
            for v in bad.as_array().unwrap() {
                assert!(!own.set(setting, Which::User, v), "{setting:?} {v}");
            }
            assert_eq!(own, before);
        }
    }

    #[test]
    fn what_the_files_do_not_say_comes_from_options() {
        let general = Prefs::from(&Config {
            scale: 0.5,
            sleep_after_secs: 600,
            shadow: true,
            ..Config::default()
        });
        assert_eq!(OwnSettings::default().over(general), general);
        let mut own = OwnSettings::default();
        own.set(Setting::Size, Which::Assistant, &json!(90));
        own.set(Setting::Shadow, Which::Assistant, &json!(false));
        own.set(Setting::Size, Which::User, &json!(120));
        own.set(Setting::SleepAfter, Which::User, &json!(3));
        let used = own.over(general);
        assert_eq!(
            used,
            Prefs {
                scale: 1.2,
                sleep_after_secs: 180,
                shadow: false,
                ..general
            }
        );
        assert_eq!(own.source(Setting::Size), Some(Which::User));
        assert_eq!(own.source(Setting::Shadow), Some(Which::Assistant));
        assert_eq!(own.source(Setting::AutoWake), None);
    }

    #[test]
    fn names_and_texts() {
        for (i, s) in Setting::ALL.into_iter().enumerate() {
            assert_eq!(s as usize, i);
            assert_eq!(Setting::from_name(s.name()), Some(s));
            s.label().check_in_every_language();
            s.values().check_in_every_language();
        }
        assert_eq!(Setting::from_name("speed"), None);
        assert!(Setting::Size.values().text().contains("30 to 200"));
    }
}
