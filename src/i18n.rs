//! Minimal i18n: flat JSON string tables embedded from `locales/*.json`.
//!
//! Adding a language = adding `locales/<code>.json` (with a `language.name` key).

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

pub const FALLBACK: &str = "en";
pub const AUTO: &str = "auto";

type Table = HashMap<String, String>;

fn tables() -> &'static HashMap<&'static str, Table> {
    static TABLES: OnceLock<HashMap<&'static str, Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        LOCALES
            .iter()
            .map(|(code, json)| {
                let table: Table = serde_json::from_str(json)
                    .unwrap_or_else(|e| panic!("invalid locale file {code}.json: {e}"));
                (*code, table)
            })
            .collect()
    })
}

fn current() -> &'static RwLock<String> {
    static CURRENT: OnceLock<RwLock<String>> = OnceLock::new();
    CURRENT.get_or_init(|| RwLock::new(FALLBACK.to_string()))
}

/// Available languages as `(code, display name)`, sorted by code.
pub fn available() -> Vec<(&'static str, String)> {
    LOCALES
        .iter()
        .map(|(code, _)| {
            let name = tables()[code]
                .get("language.name")
                .cloned()
                .unwrap_or_else(|| code.to_string());
            (*code, name)
        })
        .collect()
}

/// Resolves a preference (`"auto"` or a language code) to a supported language code.
pub fn resolve(pref: &str) -> String {
    let wanted = if pref == AUTO {
        crate::platform::system_ui_language().unwrap_or_default()
    } else {
        pref.to_string()
    };
    let wanted = wanted.to_lowercase();
    // Accept both exact codes ("es") and regional tags ("es-AR").
    let base = wanted.split(['-', '_']).next().unwrap_or("");
    for candidate in [wanted.as_str(), base] {
        if tables().contains_key(candidate) {
            return candidate.to_string();
        }
    }
    FALLBACK.to_string()
}

pub fn set_language(pref: &str) {
    *current().write().unwrap() = resolve(pref);
}

/// The code of the current language.
pub fn language() -> String {
    current().read().unwrap().clone()
}

/// Translates `key` in the current language, falling back to English and then the key itself.
pub fn t(key: &str) -> String {
    let lang = current().read().unwrap();
    tables()
        .get(lang.as_str())
        .and_then(|t| t.get(key))
        .or_else(|| tables().get(FALLBACK).and_then(|t| t.get(key)))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

/// Translates `key` and replaces `{name}` placeholders.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    let mut s = t(key);
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

/// A text of the locale files with its values. It is made where something
/// happens, and turned into words where it is shown, in the language of then.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    key: &'static str,
    args: Vec<(&'static str, Arg)>,
}

#[derive(Debug, Clone, PartialEq)]
enum Arg {
    Text(String),
    Message(Message),
}

impl Message {
    pub fn new(key: &'static str) -> Self {
        Self {
            key,
            args: Vec::new(),
        }
    }

    pub fn arg(mut self, name: &'static str, value: impl ToString) -> Self {
        self.args.push((name, Arg::Text(value.to_string())));
        self
    }

    /// A value that is itself a text of the locale files.
    pub fn nested(mut self, name: &'static str, value: Message) -> Self {
        self.args.push((name, Arg::Message(value)));
        self
    }

    pub fn text(&self) -> String {
        let mut s = t(self.key);
        for (name, arg) in &self.args {
            let value = match arg {
                Arg::Text(t) => t.clone(),
                Arg::Message(m) => m.text(),
            };
            s = s.replace(&format!("{{{name}}}"), &value);
        }
        s
    }

    /// Every locale has the text, with exactly these placeholders.
    #[cfg(test)]
    pub fn check_in_every_language(&self) {
        for (code, table) in tables() {
            let text = table
                .get(self.key)
                .unwrap_or_else(|| panic!("{code}.json is missing {}", self.key));
            let mut left = text.clone();
            for (name, _) in &self.args {
                let mark = format!("{{{name}}}");
                assert!(text.contains(&mark), "{code} {}: no {mark}", self.key);
                left = left.replace(&mark, "");
            }
            assert!(!left.contains('{'), "{code} {}: {left}", self.key);
        }
        for (_, arg) in &self.args {
            if let Arg::Message(m) = arg {
                m.check_in_every_language();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_locales_have_the_same_keys_as_english() {
        let en = &tables()[FALLBACK];
        for (code, table) in tables() {
            for key in en.keys() {
                assert!(table.contains_key(key), "{code}.json is missing {key}");
            }
        }
    }

    #[test]
    fn the_character_is_called_an_assistant() {
        for (code, table) in tables() {
            for (key, text) in table {
                let mut text = text.to_lowercase();
                for ok in ["codex-pet", "{pet}", "pet.json"] {
                    text = text.replace(ok, "");
                }
                let mut words = text.split(|c: char| !c.is_alphanumeric());
                let old = words.find(|w| ["pet", "pets", "mascota", "mascotas"].contains(w));
                assert_eq!(old, None, "{code}.json {key}");
            }
        }
    }

    #[test]
    fn resolves_regional_tags() {
        assert_eq!(resolve("es-AR"), "es");
        assert_eq!(resolve("fr-FR"), "en");
        assert_eq!(resolve("en"), "en");
    }
}
