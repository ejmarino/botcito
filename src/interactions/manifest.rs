//! `plugin.json`: who made a plugin, its texts in each language, its settings
//! and the animation actions it brings. See design D5 and D14 of
//! `openspec/changes/interaction-plugins`.

use super::Grab;
use crate::i18n::{self, Message};
use crate::recipes::{Action, PluginAction};
use action_plugin::{Settings, abi};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

/// Biggest `plugin.json`.
pub const MAX_MANIFEST: u64 = 256 << 10;
const MAX_ID: usize = 40;
const MAX_NAME: usize = 60;
const MAX_TEXT: usize = 400;
const MAX_SETTINGS: usize = 20;
const MAX_OPTIONS: usize = 8;
const MAX_ACTIONS: usize = 40;

/// Values that the user chose, by the name of the setting.
pub type Saved = BTreeMap<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub enum ManifestError {
    /// Made for a newer or an older Botcito.
    Newer,
    Older,
    Json {
        line: usize,
        column: usize,
    },
    /// The field that is missing or wrong.
    Field(String),
}

impl ManifestError {
    pub fn message(&self) -> Message {
        match self {
            ManifestError::Newer => Message::new("plugin_error.newer"),
            ManifestError::Older => Message::new("plugin_error.older"),
            ManifestError::Json { line, column } => Message::new("plugin_error.json")
                .arg("line", line)
                .arg("column", column),
            ManifestError::Field(field) => Message::new("plugin_error.field").arg("field", field),
        }
    }
}

/// A text in some languages, English for sure.
#[derive(Debug, Clone, PartialEq)]
pub struct Texts(BTreeMap<String, String>);

impl Texts {
    /// In the language of the UI, or in English.
    pub fn text(&self) -> String {
        let here = self.0.get(&i18n::language());
        let text = here.or_else(|| self.0.get(i18n::FALLBACK));
        text.cloned().unwrap_or_default()
    }

    #[cfg(test)]
    fn languages(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Toggle {
        default: bool,
    },
    /// Values with their names.
    Choice {
        default: String,
        options: Vec<(String, Texts)>,
    },
    Number {
        default: f64,
        min: f64,
        max: f64,
        step: f64,
        unit: String,
    },
}

/// A setting that Options shows under the plugin.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub key: String,
    pub name: Texts,
    pub kind: Kind,
}

/// Whole numbers without decimals.
fn number(v: f64) -> Value {
    if v.fract() == 0. && v.abs() < 1e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

impl Setting {
    /// The saved value if it fits, or the default.
    pub fn value(&self, saved: Option<&Value>) -> Value {
        match &self.kind {
            Kind::Toggle { default } => {
                json!(saved.and_then(Value::as_bool).unwrap_or(*default))
            }
            Kind::Choice { default, options } => {
                let saved = saved.and_then(Value::as_str);
                let ok = saved.filter(|s| options.iter().any(|(v, _)| v == s));
                json!(ok.unwrap_or(default))
            }
            Kind::Number {
                default, min, max, ..
            } => {
                let saved = saved.and_then(Value::as_f64);
                number(
                    saved
                        .filter(|v| (*min..=*max).contains(v))
                        .unwrap_or(*default),
                )
            }
        }
    }

    /// A number one step up or down, within its limits.
    pub fn stepped(&self, saved: Option<&Value>, up: bool) -> Value {
        let now = self.value(saved);
        let Kind::Number { min, max, step, .. } = &self.kind else {
            return now;
        };
        let now = now.as_f64().unwrap_or(*min);
        let to = if up { now + step } else { now - step };
        // Adding decimals leaves dust, as in 0.30000000000000004.
        let to = (to.clamp(*min, *max) * 1e6).round() / 1e6;
        number(to)
    }

    /// The value as Options shows it.
    pub fn shown(&self, value: &Value) -> String {
        match &self.kind {
            Kind::Number { unit, .. } => format!("{value}{unit}"),
            _ => value.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    pub author: String,
    pub name: Texts,
    pub description: Option<Texts>,
    pub grab: Grab,
    pub settings: Vec<Setting>,
    pub actions: Vec<PluginAction>,
}

/// Reads the fields of an object, and remembers where it is for the errors.
struct Fields<'a> {
    map: &'a Map<String, Value>,
    path: String,
}

type Result<T> = std::result::Result<T, ManifestError>;

impl<'a> Fields<'a> {
    fn of(value: &'a Value, path: String) -> Result<Self> {
        match value.as_object() {
            Some(map) => Ok(Self { map, path }),
            None => Err(ManifestError::Field(path)),
        }
    }

    fn at(&self, name: &str) -> String {
        if self.path.is_empty() {
            name.to_string()
        } else {
            format!("{}.{name}", self.path)
        }
    }

    fn wrong<T>(&self, name: &str) -> Result<T> {
        Err(ManifestError::Field(self.at(name)))
    }

    fn get(&self, name: &str) -> Option<&'a Value> {
        self.map.get(name)
    }

    /// A short text on one line, not empty.
    fn line(&self, name: &str, max: usize) -> Result<String> {
        let text = self.get(name).and_then(Value::as_str);
        match text.and_then(|t| one_line(t, max)) {
            Some(t) => Ok(t),
            None => self.wrong(name),
        }
    }

    fn texts(&self, name: &str, max: usize) -> Result<Texts> {
        let Some(map) = self.get(name).and_then(Value::as_object) else {
            return self.wrong(name);
        };
        let mut out = BTreeMap::new();
        for (language, text) in map {
            match text.as_str().and_then(|t| one_line(t, max)) {
                Some(t) => out.insert(language.to_lowercase(), t),
                None => return self.wrong(&format!("{name}.{language}")),
            };
        }
        if !out.contains_key(i18n::FALLBACK) {
            return self.wrong(&format!("{name}.{}", i18n::FALLBACK));
        }
        Ok(Texts(out))
    }

    /// An optional number within limits.
    fn number(&self, name: &str, default: f64, min: f64, max: f64) -> Result<f64> {
        match self.get(name) {
            None => Ok(default),
            Some(v) => match v.as_f64().filter(|v| (min..=max).contains(v)) {
                Some(v) => Ok(v),
                None => self.wrong(name),
            },
        }
    }

    fn any_number(&self, name: &str) -> Result<f64> {
        match self.get(name).and_then(Value::as_f64) {
            Some(v) if v.abs() <= 1e9 => Ok(v),
            _ => self.wrong(name),
        }
    }

    /// An optional list, with the place of each item.
    fn list(&self, name: &str, max: usize) -> Result<Vec<(&'a Value, String)>> {
        match self.get(name) {
            None => Ok(Vec::new()),
            Some(Value::Array(list)) if list.len() <= max => Ok(list
                .iter()
                .enumerate()
                .map(|(i, v)| (v, format!("{}[{i}]", self.at(name))))
                .collect()),
            Some(_) => self.wrong(name),
        }
    }
}

fn one_line(text: &str, max: usize) -> Option<String> {
    let text = text.trim();
    let ok = !text.is_empty() && text.chars().count() <= max && !text.contains(char::is_control);
    ok.then(|| text.to_string())
}

fn is_name(text: &str, extra: char) -> bool {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == extra;
    !text.is_empty() && text.len() <= MAX_ID && text.chars().all(ok)
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest> {
        let text = text.trim_start_matches('\u{feff}');
        let root: Value = serde_json::from_str(text).map_err(|e| ManifestError::Json {
            line: e.line(),
            column: e.column(),
        })?;
        let f = Fields::of(&root, String::new())
            .map_err(|_| ManifestError::Json { line: 1, column: 1 })?;
        // First of all: the rest can be different in another version.
        match f.get("api").and_then(Value::as_u64) {
            Some(api) if api > abi::API.into() => return Err(ManifestError::Newer),
            Some(api) if api < abi::API.into() => return Err(ManifestError::Older),
            Some(_) => {}
            None => return f.wrong("api"),
        }
        let id = f.line("id", MAX_ID)?;
        if !is_name(&id, '-') {
            return f.wrong("id");
        }
        let description = match f.get("description") {
            None => None,
            Some(_) => Some(f.texts("description", MAX_TEXT)?),
        };
        let after = f.number("grab_after_ms", 0., 0., 1000.)?;
        let mut settings: Vec<Setting> = Vec::new();
        for (item, path) in f.list("settings", MAX_SETTINGS)? {
            let item = Fields::of(item, path)?;
            let setting = parse_setting(&item)?;
            if settings.iter().any(|s| s.key == setting.key) {
                return item.wrong("key");
            }
            settings.push(setting);
        }
        Ok(Manifest {
            id,
            version: f.line("version", 20)?,
            author: f.line("author", MAX_NAME)?,
            name: f.texts("name", MAX_NAME)?,
            description,
            grab: Grab {
                after: Duration::from_millis(after as u64),
                margin: f.number("grab_margin", 8., 0., 20.)? as f32,
            },
            settings,
            actions: parse_actions(&f)?,
        })
    }

    /// Every setting with the value in use.
    pub fn values(&self, saved: Option<&Saved>) -> Settings {
        let value = |s: &Setting| s.value(saved.and_then(|m| m.get(&s.key)));
        let all = self.settings.iter().map(|s| (s.key.clone(), value(s)));
        Settings(all.collect())
    }
}

fn parse_setting(f: &Fields) -> Result<Setting> {
    let key = f.line("key", MAX_ID)?;
    if !is_name(&key, '_') {
        return f.wrong("key");
    }
    let kind = match f.get("type").and_then(Value::as_str) {
        Some("toggle") => match f.get("default").and_then(Value::as_bool) {
            Some(default) => Kind::Toggle { default },
            None => return f.wrong("default"),
        },
        Some("choice") => {
            let mut options: Vec<(String, Texts)> = Vec::new();
            for (item, path) in f.list("options", MAX_OPTIONS)? {
                let item = Fields::of(item, path)?;
                let value = item.line("value", MAX_ID)?;
                if options.iter().any(|o| o.0 == value) {
                    return item.wrong("value");
                }
                options.push((value, item.texts("name", MAX_NAME)?));
            }
            if options.is_empty() {
                return f.wrong("options");
            }
            let default = f.line("default", MAX_ID)?;
            if !options.iter().any(|o| o.0 == default) {
                return f.wrong("default");
            }
            Kind::Choice { default, options }
        }
        Some("number") => {
            let (min, max) = (f.any_number("min")?, f.any_number("max")?);
            if min >= max {
                return f.wrong("max");
            }
            let step = f.any_number("step")?;
            if step <= 0. {
                return f.wrong("step");
            }
            let default = f.any_number("default")?;
            if !(min..=max).contains(&default) {
                return f.wrong("default");
            }
            let unit = match f.get("unit") {
                None => String::new(),
                // The space before it is up to the plugin.
                Some(Value::String(u)) if one_line(u, 10).is_some() => u.clone(),
                Some(_) => return f.wrong("unit"),
            };
            Kind::Number {
                default,
                min,
                max,
                step,
                unit,
            }
        }
        _ => return f.wrong("type"),
    };
    Ok(Setting {
        key,
        name: f.texts("name", MAX_NAME)?,
        kind,
    })
}

fn parse_actions(f: &Fields) -> Result<Vec<PluginAction>> {
    let Some(actions) = f.get("actions") else {
        return Ok(Vec::new());
    };
    let Some(actions) = actions.as_object().filter(|a| a.len() <= MAX_ACTIONS) else {
        return f.wrong("actions");
    };
    let mut out = Vec::new();
    for (name, recipe) in actions {
        // Botcito's own can be used as they are, not brought by a plugin.
        let ours = Action::from_name(name).is_some() || name == "gaze";
        let action = PluginAction::parse(name, recipe);
        match action.filter(|_| is_name(name, '_') && !ours) {
            Some(action) => out.push(action),
            None => return f.wrong(&format!("actions.{name}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// The `plugin.json` of every bundled plugin.
    pub fn bundled() -> Vec<Manifest> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("action-plugins");
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path().join("plugin.json"))
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        let read = |p: &PathBuf| Manifest::parse(&std::fs::read_to_string(p).unwrap()).unwrap();
        files.iter().map(read).collect()
    }

    fn full() -> Value {
        json!({
            "api": 1, "id": "my-one", "version": "0.2", "author": "Somebody",
            "name": { "en": "Mine", "es": "Mío" },
            "grab_after_ms": 500, "grab_margin": 2,
            "settings": [
                { "key": "on", "type": "toggle", "default": true, "name": { "en": "On" } },
                { "key": "colour", "type": "choice", "default": "red", "name": { "en": "Colour" },
                  "options": [ { "value": "red", "name": { "en": "Red" } },
                               { "value": "blue", "name": { "en": "Blue", "es": "Azul" } } ] },
                { "key": "size", "type": "number", "min": 1, "max": 5, "step": 1, "default": 2,
                  "unit": " px", "name": { "en": "Size" } },
                { "key": "fine", "type": "number", "min": 0, "max": 1, "step": 0.1,
                  "default": 0.2, "name": { "en": "Fine" } } ],
            "actions": {
                "my_spin": { "row": "jumping", "loop": [[1, 100], [2, 100]] },
                "my_run": { "row": 1, "loop": [0, 2, 4] } }
        })
    }

    fn parse(v: &Value) -> Result<Manifest> {
        Manifest::parse(&v.to_string())
    }

    #[test]
    fn a_full_manifest_and_the_smallest_one() {
        let m = parse(&full()).unwrap();
        assert_eq!((m.id.as_str(), m.version.as_str()), ("my-one", "0.2"));
        assert_eq!(m.grab.after, Duration::from_millis(500));
        assert_eq!(m.grab.margin, 2.);
        assert_eq!((m.settings.len(), m.actions.len()), (4, 2));
        let mut speed: Vec<_> = m
            .actions
            .iter()
            .map(|a| (&*a.name, a.follows_speed))
            .collect();
        speed.sort();
        assert_eq!(speed, [("my_run", true), ("my_spin", false)]);

        let small = json!({ "api": 1, "id": "x", "version": "1", "author": "a",
                            "name": { "en": "X" }, "from_the_future": [] });
        let m = parse(&small).unwrap();
        assert_eq!(m.grab.after, Duration::ZERO);
        assert!(m.settings.is_empty() && m.actions.is_empty() && m.description.is_none());
        // With the mark that some editors write.
        assert!(Manifest::parse(&format!("\u{feff}{small}")).is_ok());
    }

    #[test]
    fn versions_of_the_interface() {
        // Nothing else is looked at: it may have another shape.
        assert_eq!(parse(&json!({"api": 2})), Err(ManifestError::Newer));
        assert_eq!(parse(&json!({"api": 0})), Err(ManifestError::Older));
    }

    #[test]
    fn what_is_wrong_is_named() {
        let long = "x".repeat(61);
        let cases = [
            ("/api", json!("1"), "api"),
            ("/id", json!("My One"), "id"),
            ("/id", json!("../x"), "id"),
            ("/author", json!(""), "author"),
            ("/author", json!("a\nb"), "author"),
            ("/name", json!({ "es": "Mío" }), "name.en"),
            ("/name", json!("Mine"), "name"),
            ("/name/en", json!(long), "name.en"),
            ("/grab_after_ms", json!(1001), "grab_after_ms"),
            ("/grab_margin", json!(-1), "grab_margin"),
            ("/settings", json!({}), "settings"),
            ("/settings/0", json!(1), "settings[0]"),
            ("/settings/0/type", json!("text"), "settings[0].type"),
            ("/settings/0/default", json!(1), "settings[0].default"),
            ("/settings/1/key", json!("on"), "settings[1].key"),
            ("/settings/1/default", json!("green"), "settings[1].default"),
            ("/settings/1/options", json!([]), "settings[1].options"),
            (
                "/settings/1/options/1/value",
                json!("red"),
                "settings[1].options[1].value",
            ),
            ("/settings/2/max", json!(1), "settings[2].max"),
            ("/settings/2/step", json!(0), "settings[2].step"),
            ("/settings/2/default", json!(9), "settings[2].default"),
            ("/actions/my_run/row", json!("up"), "actions.my_run"),
            ("/actions/my_run/loop", json!([]), "actions.my_run"),
            (
                "/actions/my_spin/loop",
                json!([[9, 100]]),
                "actions.my_spin",
            ),
        ];
        for (at, value, field) in cases {
            let mut m = full();
            *m.pointer_mut(at).unwrap() = value;
            let e = Err(ManifestError::Field(field.into()));
            assert_eq!(parse(&m), e, "{at}");
        }
        // The names of Botcito's own actions are taken.
        for name in ["wave", "gaze", "Bad Name"] {
            let mut m = full();
            m["actions"][name] = json!({ "row": 0, "loop": [[0, 100]] });
            let field = format!("actions.{name}");
            assert_eq!(parse(&m), Err(ManifestError::Field(field)));
        }
        let e = Manifest::parse("{\n \"api\": 1,,\n}");
        assert_eq!(
            e,
            Err(ManifestError::Json {
                line: 2,
                column: 11
            })
        );
        for text in ["", "[]", "nope"] {
            assert!(matches!(
                Manifest::parse(text),
                Err(ManifestError::Json { .. })
            ));
        }
    }

    #[test]
    fn saved_values_that_do_not_fit_become_the_default() {
        let m = parse(&full()).unwrap();
        let saved = |list: &[(&str, Value)]| -> Saved {
            list.iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect()
        };
        let all = |s: &Saved| Value::Object(m.values(Some(s)).0);
        let default = json!({ "on": true, "colour": "red", "size": 2, "fine": 0.2 });
        assert_eq!(Value::Object(m.values(None).0), default);
        let good = saved(&[
            ("on", json!(false)),
            ("colour", json!("blue")),
            ("size", json!(5)),
            ("fine", json!(0.9)),
        ]);
        assert_eq!(
            all(&good),
            json!({ "on": false, "colour": "blue", "size": 5, "fine": 0.9 })
        );
        let bad = saved(&[
            ("on", json!("no")),
            ("colour", json!("green")),
            ("size", json!(6)),
            ("fine", json!(null)),
            ("gone", json!(1)),
        ]);
        assert_eq!(all(&bad), default);
    }

    #[test]
    fn numbers_go_up_and_down_within_their_limits() {
        let m = parse(&full()).unwrap();
        let (size, fine) = (&m.settings[2], &m.settings[3]);
        assert_eq!(size.stepped(None, true), json!(3));
        assert_eq!(size.stepped(Some(&json!(5)), true), json!(5));
        assert_eq!(size.stepped(Some(&json!(1)), false), json!(1));
        assert_eq!(size.shown(&json!(3)), "3 px");
        assert_eq!(fine.stepped(None, true), json!(0.3));
        assert_eq!(fine.stepped(Some(&json!(0.7)), true), json!(0.8));
        assert_eq!(fine.stepped(Some(&json!(0.1)), false), json!(0));
    }

    #[test]
    fn bundled_plugins_have_every_text_in_every_language() {
        let mut codes: Vec<&str> = i18n::available().into_iter().map(|l| l.0).collect();
        codes.sort_unstable();
        let all = bundled();
        assert!(all.len() >= 2);
        for m in &all {
            let mut texts = vec![&m.name, m.description.as_ref().unwrap()];
            for s in &m.settings {
                texts.push(&s.name);
                if let Kind::Choice { options, .. } = &s.kind {
                    texts.extend(options.iter().map(|o| &o.1));
                }
            }
            for t in texts {
                assert_eq!(t.languages(), codes, "{} {t:?}", m.id);
            }
        }
    }

    #[test]
    fn the_guide_has_the_example_as_it_is_and_the_start_as_it_comes() {
        let read = |name: &str| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
            std::fs::read_to_string(dir.join(name))
                .unwrap()
                .replace("\r\n", "\n")
        };
        let guide = read("action-plugins.md");
        let manifest = read("action-plugin-example/plugin.json");
        assert!(guide.contains(manifest.trim()));
        assert!(guide.contains(read("action-plugin-example/src/lib.rs").trim()));
        let m = Manifest::parse(&manifest).unwrap();
        let shown = guide
            .split("```json\n")
            .find(|b| b.contains("\"overlay\""))
            .unwrap();
        let shown: Value = serde_json::from_str(shown.split("```").next().unwrap()).unwrap();
        let start: action_plugin::Start = serde_json::from_value(shown.clone()).unwrap();
        assert_eq!(start.settings, m.values(None));
        assert!(start.travel.area.contains(start.craft().flyer().body));
        // The same fields, and no more: numbers may be written in another way.
        let keys = |v: &Value| -> Vec<String> {
            let mut out = Vec::new();
            fn walk(v: &Value, at: &str, out: &mut Vec<String>) {
                if let Some(map) = v.as_object() {
                    for (k, v) in map {
                        out.push(format!("{at}.{k}"));
                        walk(v, &format!("{at}.{k}"), out);
                    }
                }
            }
            walk(v, "", &mut out);
            out.sort();
            out
        };
        assert_eq!(keys(&shown), keys(&serde_json::to_value(&start).unwrap()));
    }

    #[test]
    fn every_error_has_a_text_in_every_language() {
        for e in [
            ManifestError::Newer,
            ManifestError::Older,
            ManifestError::Json { line: 1, column: 2 },
            ManifestError::Field("x".into()),
        ] {
            e.message().check_in_every_language();
        }
    }
}
