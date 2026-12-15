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
    fn resolves_regional_tags() {
        assert_eq!(resolve("es-AR"), "es");
        assert_eq!(resolve("fr-FR"), "en");
        assert_eq!(resolve("en"), "en");
    }
}
