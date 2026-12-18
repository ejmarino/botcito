//! The user's own `animations.json`: made as a full copy of what the assistant
//! plays, together with a note of how the original was, so that only what the
//! user really changes overrides it. See `openspec/changes/assistants-tab`.

use crate::i18n::{Message, t};
use crate::pet::{Pet, read_optional, row};
use crate::pet_data::{self, PetData};
use crate::prefs::{OwnSettings, Setting};
use crate::recipes::{Action, FILE, Frame, Gaze, Recipe, Source, Which, row_name};
use serde_json::{Value, json};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The original, as it was when the user's copy was made.
pub const BASE_FILE: &str = "animations.base.json";

/// The user's file in a data folder, to layer over the assistant's own.
pub fn user_source(dir: &Path) -> Source {
    Source {
        file: Which::User,
        text: read_optional(&dir.join(FILE)),
        base: read_optional(&dir.join(BASE_FILE)).ok().flatten(),
    }
}

/// What the user has for an assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No file: the original is used.
    None,
    /// The copy, as Botcito made it.
    Unedited,
    Edited {
        /// The original is not the one that was copied any more.
        original_changed: bool,
    },
}

pub fn state(data: &PetData, pet: &Pet) -> State {
    let read = |name| read_optional(&data.dir().join(name));
    let Ok(file) = read(FILE) else {
        return State::Edited {
            original_changed: false,
        };
    };
    let Some(file) = file else {
        return State::None;
    };
    let base = read(BASE_FILE).ok().flatten();
    let base = base.as_deref().and_then(comparable);
    if base.is_some() && comparable(&file) == base {
        return State::Unedited;
    }
    State::Edited {
        original_changed: match (base, comparable(&original_text(pet))) {
            (Some(base), Some(now)) => changed(&base, &now),
            _ => false,
        },
    }
}

/// Whether something that the base has is different now. Actions that are only
/// in one of them come from installing or removing an interaction.
fn changed(base: &Value, now: &Value) -> bool {
    let of = |v: &Value, part: &str| v[part].as_object().cloned().unwrap_or_default();
    let (was, is) = (of(base, "actions"), of(now, "actions"));
    of(base, "settings") != of(now, "settings")
        || was.iter().any(|(k, v)| is.get(k).is_some_and(|n| n != v))
}

/// The contents of a file without its notes, to tell whether two say the same.
fn comparable(text: &str) -> Option<Value> {
    let mut file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if let Some(settings) = file.get_mut("settings").and_then(Value::as_object_mut) {
        settings.retain(|name, _| !name.starts_with('_'));
    }
    Some(file)
}

/// The user's file, made now if there is none. A copy that was never edited is
/// brought up to date with the original.
pub fn ensure(data: &PetData, pet: &Pet) -> io::Result<PathBuf> {
    let state = state(data, pet);
    let path = data.dir().join(FILE);
    let original = original_text(pet);
    data.locked(|dir| {
        let stale = || {
            let base = read_optional(&dir.join(BASE_FILE)).ok().flatten();
            base.as_deref().and_then(comparable) != comparable(&original)
        };
        if state == State::None || state == State::Unedited && stale() {
            // The base first: a copy without it would override everything.
            pet_data::replace_file(&dir.join(BASE_FILE), &original, 0)?;
            pet_data::replace_file(&path, &original, 0)?;
        }
        Ok(path.clone())
    })
}

/// Goes back to the original. The user's file is kept as a backup.
pub fn restore(data: &PetData) -> io::Result<()> {
    data.locked(|dir| {
        let path = dir.join(FILE);
        if path.exists() {
            pet_data::rotate_backups(&path, pet_data::BACKUPS)?;
            std::fs::remove_file(&path)?;
        }
        match std::fs::remove_file(dir.join(BASE_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    })
}

/// When an action comes after these, the file gets a blank line.
const GROUP_ENDS: [Action; 4] = [
    Action::Wake,
    Action::Stir,
    Action::WalkLeft,
    Action::ChatFailed,
];

/// What the assistant plays without the user's file, and every setting, as a
/// recipe file with one action per line. A setting is `null` unless the
/// assistant has its own: today's values of Options must not end up here.
pub fn original_text(pet: &Pet) -> String {
    let pet = pet.original();
    let counts = pet.row_counts();
    let mut lines = Vec::new();
    for a in Action::ALL {
        let recipe = drawn(pet.recipes.get(a), &counts);
        let json = recipe_json(a.speed_driven(), &recipe);
        lines.push((a.name(), json, GROUP_ENDS.contains(&a)));
        if a == Action::WalkLeft {
            lines.push(("gaze", gaze_json(&pet.recipes.gaze), true));
        }
    }
    for (a, recipe) in pet.recipes.of_plugins() {
        let json = recipe_json(a.follows_speed, &drawn(recipe, &counts));
        lines.push((&a.name, json, false));
    }
    let last = lines.len() - 1;
    let mut out = String::from("{\n  \"version\": 1,\n\n");
    out.push_str(&settings_text(&pet.recipes.settings));
    out.push_str("  \"actions\": {\n");
    for (i, (name, value, gap)) in lines.into_iter().enumerate() {
        let comma = if i == last { "" } else { "," };
        let gap = if gap && i != last { "\n" } else { "" };
        out.push_str(&format!("    \"{name}\": {value}{comma}\n{gap}"));
    }
    out.push_str("  }\n}\n");
    out
}

/// The `settings` part, with a note about each one.
fn settings_text(own: &OwnSettings) -> String {
    let mut help = vec![t("settings.help")];
    help.extend(Setting::ALL.map(|s| setting_help(s).text()));
    let help: Vec<String> = help.iter().map(|h| format!("      {}", json!(h))).collect();
    let mut lines = vec![format!("    \"_help\": [\n{}\n    ]", help.join(",\n"))];
    for s in Setting::ALL {
        let value = own.value(s).unwrap_or(&Value::Null);
        lines.push(format!("    \"{}\": {value}", s.name()));
    }
    format!("  \"settings\": {{\n{}\n  }},\n\n", lines.join(",\n"))
}

fn setting_help(s: Setting) -> Message {
    Message::new("settings.help_line")
        .arg("name", s.name())
        .nested("label", s.label())
        .nested("values", s.values())
}

/// The recipe with only cells that exist: what is really seen, because a
/// column that is not drawn shows the last one, and an empty row the idle pose.
fn drawn(recipe: &Recipe, counts: &[usize]) -> Recipe {
    let n = counts.get(recipe.row).copied().unwrap_or(0);
    let map = |frames: &[Frame]| -> Vec<Frame> {
        let column = |c: usize| if n == 0 { 0 } else { c.min(n - 1) };
        frames.iter().map(|f| (column(f.0), f.1)).collect()
    };
    Recipe {
        row: if n == 0 { row::IDLE } else { recipe.row },
        intro: map(&recipe.intro),
        looped: map(&recipe.looped),
        outro: map(&recipe.outro),
        hold: recipe.hold,
    }
}

fn recipe_json(follows_speed: bool, r: &Recipe) -> String {
    let frames = |list: &[Frame]| -> Value {
        list.iter()
            .map(|&(col, ms)| {
                if follows_speed {
                    json!(col)
                } else {
                    json!([col, ms])
                }
            })
            .collect()
    };
    let mut fields = vec![("row", json!(row_name(r.row)))];
    for (name, list) in [
        ("intro", &r.intro),
        ("loop", &r.looped),
        ("outro", &r.outro),
    ] {
        if !list.is_empty() {
            fields.push((name, frames(list)));
        }
    }
    if r.hold {
        fields.push(("hold", json!(true)));
    }
    object(&fields)
}

fn gaze_json(g: &Gaze) -> String {
    object(&[
        ("step_ms", json!(g.step_ms)),
        ("deadzone", json!([row_name(g.deadzone.0), g.deadzone.1])),
    ])
}

/// `{ "a": 1, "b": [[0, 100]] }`
fn object(fields: &[(&str, Value)]) -> String {
    let fields: Vec<String> = fields
        .iter()
        .map(|(name, v)| format!("\"{name}\": {}", spaced(v)))
        .collect();
    format!("{{ {} }}", fields.join(", "))
}

/// A value on one line, with a space after each comma.
fn spaced(v: &Value) -> String {
    match v {
        Value::Array(list) => {
            let items: Vec<String> = list.iter().map(spaced).collect();
            format!("[{}]", items.join(", "))
        }
        _ => v.to_string(),
    }
}

/// Date and size of the user's file; `None` when there is none.
pub type Stamp = Option<(SystemTime, u64)>;

pub fn stamp(dir: &Path) -> Stamp {
    let meta = std::fs::metadata(dir.join(FILE)).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Tells when the user's file has to be read again. An editor may save in more
/// than one step, so a change only counts once two looks in a row agree.
#[derive(Debug, Default)]
pub struct Watch {
    dir: PathBuf,
    last: Option<Stamp>,
    applied: Option<Stamp>,
}

impl Watch {
    /// One look at the file of `dir`. True when it should be read: it has
    /// settled and is not the one in use.
    pub fn look(&mut self, dir: &Path, now: Stamp) -> bool {
        if self.dir != dir {
            *self = Watch {
                dir: dir.to_path_buf(),
                ..Default::default()
            };
        }
        let settled = self.last == Some(now);
        self.last = Some(now);
        settled && self.applied != Some(now)
    }

    /// The file as of the last look is in use.
    pub fn applied(&mut self) {
        self.applied = self.last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet_data::tests::temp_root;
    use crate::recipes::{Recipes, default_recipe};

    /// The recipes with the files of `data` on top.
    fn resolve(pet: &Pet, data: &PetData) -> Recipes {
        pet.with_recipes_in(Some(data.dir())).recipes
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn the_copy_has_the_same_values_as_the_original() {
        let root = temp_root("copy");
        let pet = Pet::bundled("otto");
        let data = PetData::new(&root, "otto");
        assert_eq!(state(&data, &pet), State::None);
        let path = ensure(&data, &pet).unwrap();
        assert_eq!(path, root.join("otto").join(FILE));
        let own = include_str!("../assets/pets/otto/animations.json");
        assert_eq!(
            comparable(&read(&path)).unwrap()["actions"],
            comparable(own).unwrap()["actions"]
        );
        assert_eq!(read(&path), read(&root.join("otto").join(BASE_FILE)));
        assert_eq!(state(&data, &pet), State::Unedited);
        assert_eq!(resolve(&pet, &data), pet.recipes);
        // Nothing else was written.
        assert_eq!(std::fs::read_dir(root.join("otto")).unwrap().count(), 2);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_defaults_as_a_file_load_cleanly_and_change_nothing() {
        for (own, has_look) in [
            (Ok(None), true),
            (Ok(Some("{broken")), true),
            (Ok(None), false),
        ] {
            let own: Result<Option<&str>, ()> = own;
            let pet = Pet::for_tests(own.unwrap(), has_look);
            assert_eq!(pet.has_look(), has_look);
            let text = original_text(&pet);
            let alone = Source {
                file: Which::User,
                text: Ok(Some(text.clone())),
                base: None,
            };
            let rs = Recipes::resolve(has_look, &pet.row_counts(), &[alone]);
            assert!(rs.warnings.is_empty(), "{:?}", rs.warnings);
            for a in Action::ALL {
                assert!(text.contains(&format!("\"{}\": {{", a.name())));
                assert_eq!(rs.get(a), &default_recipe(a, has_look), "{a:?}");
            }
            assert_eq!(rs.gaze, Gaze::default());
        }
    }

    #[test]
    fn the_copy_shows_every_setting_and_pins_none() {
        let root = temp_root("settings");
        let data = PetData::new(&root, "x");
        let file = |size: &str| format!(r#"{{"version":1,"settings":{{{size}}}}}"#);
        let plain = Pet::for_tests(None, true);
        let path = ensure(&data, &plain).unwrap();
        let copy: Value = serde_json::from_str(&read(&path)).unwrap();
        for s in Setting::ALL {
            assert_eq!(copy["settings"][s.name()], Value::Null);
            let help = copy["settings"]["_help"].as_array().unwrap();
            let start = format!("{} ", s.name());
            let about = |h: &&Value| h.as_str().unwrap().starts_with(&start);
            assert_eq!(help.iter().filter(about).count(), 1, "{start}");
        }
        assert_eq!(resolve(&plain, &data), plain.recipes);
        assert_eq!(plain.recipes.settings, OwnSettings::default());

        // The assistant's own value is shown, and followed while not edited.
        restore(&data).unwrap();
        let before = Pet::for_tests(Some(&file("\"size\": 90")), true);
        let after = Pet::for_tests(Some(&file("\"size\": 100")), true);
        ensure(&data, &before).unwrap();
        assert!(read(&path).contains("\"size\": 90,"));
        let edited = read(&path).replace("[[0, 1000]]", "[[0, 500]]");
        std::fs::write(&path, &edited).unwrap();
        let size = |pet: &Pet| {
            let own = resolve(pet, &data).settings;
            (own.value(Setting::Size).cloned(), own.source(Setting::Size))
        };
        assert_eq!(size(&after), (Some(json!(100)), Some(Which::Assistant)));
        std::fs::write(&path, edited.replace("\"size\": 90", "\"size\": 150")).unwrap();
        assert_eq!(size(&after), (Some(json!(150)), Some(Which::User)));
        // Notes are not changes.
        restore(&data).unwrap();
        ensure(&data, &before).unwrap();
        let notes = read(&path).replace("\"_help\"", "\"_mine\"");
        std::fs::write(&path, notes).unwrap();
        assert_eq!(state(&data, &before), State::Unedited);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn every_setting_has_help_in_every_language() {
        Message::new("settings.help").check_in_every_language();
        for s in Setting::ALL {
            setting_help(s).check_in_every_language();
        }
    }

    #[test]
    fn only_cells_that_exist_are_written() {
        let r = default_recipe(Action::WalkRight, true);
        let short = drawn(&r, &[7, 6]);
        let columns: Vec<usize> = short.looped.iter().map(|f| f.0).collect();
        assert_eq!(columns, [0, 1, 2, 3, 4, 5, 5, 5]);
        let empty = drawn(&r, &[7, 0]);
        assert_eq!(empty.row, row::IDLE);
        assert!(empty.looped.iter().all(|f| f.0 == 0));
    }

    #[test]
    fn an_edited_file_is_never_touched_and_an_unedited_one_is_updated() {
        let root = temp_root("update");
        let data = PetData::new(&root, "x");
        let file = |sleep: u64| {
            format!(
                r#"{{"version":1,"actions":{{"sleep":{{"row":"waiting","loop":[[3,{sleep}]]}}}}}}"#
            )
        };
        let before = Pet::for_tests(Some(&file(900)), true);
        let after = Pet::for_tests(Some(&file(800)), true);
        let path = ensure(&data, &before).unwrap();
        assert!(read(&path).contains("[[3, 900]]"));
        // A later version of the assistant.
        assert_eq!(resolve(&after, &data).get(Action::Sleep).looped, [(3, 800)]);
        ensure(&data, &after).unwrap();
        assert!(read(&path).contains("[[3, 800]]"));
        assert_eq!(state(&data, &after), State::Unedited);

        // The user edits another action, and the assistant changes again.
        let mine = read(&path).replace("[[0, 1000]]", "[[0, 500]]");
        std::fs::write(&path, &mine).unwrap();
        let unchanged = State::Edited {
            original_changed: false,
        };
        assert_eq!(state(&data, &after), unchanged);
        let changed = State::Edited {
            original_changed: true,
        };
        assert_eq!(state(&data, &before), changed);
        ensure(&data, &before).unwrap();
        assert_eq!(read(&path), mine);
        let rs = resolve(&before, &data);
        assert_eq!(rs.get(Action::Rest).looped, [(0, 500)]);
        assert_eq!(rs.get(Action::Sleep).looped, [(3, 900)]);

        // Broken while being edited: the original, and still not touched.
        std::fs::write(&path, "{").unwrap();
        ensure(&data, &before).unwrap();
        assert_eq!(read(&path), "{");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_interaction_is_not_a_change_of_the_original() {
        let root = temp_root("plugins");
        let data = PetData::new(&root, "otto");
        let pet = Pet::bundled("otto");
        let path = ensure(&data, &pet).unwrap();
        let full = read(&path);
        assert!(full.contains("\"slingshot_aim\": {") && full.contains("\"stalked_thrusters\": {"));
        // A copy from before an interaction was installed.
        let without = |text: &str| {
            let mut v: Value = serde_json::from_str(text).unwrap();
            let actions = v["actions"].as_object_mut().unwrap();
            actions.remove("stalked_thrusters").unwrap();
            v.to_string()
        };
        let base = data.dir().join(BASE_FILE);
        std::fs::write(&base, without(&full)).unwrap();
        let mine = without(&full.replace("[[0, 1000]]", "[[0, 500]]"));
        std::fs::write(&path, &mine).unwrap();
        let edited = State::Edited {
            original_changed: false,
        };
        assert_eq!(state(&data, &pet), edited);
        ensure(&data, &pet).unwrap();
        assert_eq!(read(&path), mine, "an edited file is not touched");
        assert!(resolve(&pet, &data).warnings.is_empty());
        // Not edited: it gets the new action.
        std::fs::write(&path, without(&full)).unwrap();
        ensure(&data, &pet).unwrap();
        assert_eq!(read(&path), full);
        // The interaction is not there any more: only an edited action is told.
        let gone = full.replace("slingshot_aim", "gone_aim");
        std::fs::write(&base, &gone).unwrap();
        std::fs::write(&path, &gone).unwrap();
        assert_eq!(resolve(&pet, &data), pet.recipes);
        let aim = "\"gone_aim\": { \"row\": ";
        assert!(gone.contains(&format!("{aim}\"waving\"")));
        let edit = gone.replace(&format!("{aim}\"waving\""), &format!("{aim}\"idle\""));
        std::fs::write(&path, edit).unwrap();
        let problems = resolve(&pet, &data).warnings;
        assert_eq!(problems.len(), 1);
        assert!(problems[0].text().contains("gone_aim"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_made_by_hand_is_left_alone() {
        let root = temp_root("by-hand");
        let data = PetData::new(&root, "otto");
        let pet = Pet::bundled("otto");
        let mine = r#"{"version":1,"actions":{"sleep":{"row":"waiting","loop":[[3,1200],[4,1200],[5,1600]]}}}"#;
        std::fs::create_dir_all(data.dir()).unwrap();
        std::fs::write(data.dir().join(FILE), mine).unwrap();
        ensure(&data, &pet).unwrap();
        assert_eq!(read(&data.dir().join(FILE)), mine);
        assert!(!data.dir().join(BASE_FILE).exists());
        let by_hand = State::Edited {
            original_changed: false,
        };
        assert_eq!(state(&data, &pet), by_hand);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn restoring_keeps_backups_and_the_other_files() {
        let root = temp_root("restore");
        let data = PetData::new(&root, "otto");
        let pet = Pet::bundled("otto");
        data.set_personality(Some("Calm")).unwrap();
        data.set_remember_text(Some("Names")).unwrap();
        for i in 0..7 {
            let path = ensure(&data, &pet).unwrap();
            let text = read(&path).replace("[[0, 1000]]", &format!("[[0, {}]]", 100 + i));
            std::fs::write(&path, text).unwrap();
            assert_ne!(resolve(&pet, &data), pet.recipes);
            restore(&data).unwrap();
            assert_eq!(state(&data, &pet), State::None);
            assert_eq!(resolve(&pet, &data), pet.recipes);
            assert!(!data.dir().join(BASE_FILE).exists());
        }
        for n in 1..=5 {
            let bak = read(&pet_data::backup_path(&data.dir().join(FILE), n));
            assert!(bak.contains(&format!("[[0, {}]]", 107 - n)), "{n}");
        }
        assert!(!pet_data::backup_path(&data.dir().join(FILE), 6).exists());
        // Nothing to restore is fine, and makes no backup.
        restore(&data).unwrap();
        assert_eq!(data.personality().as_deref(), Some("Calm"));
        assert_eq!(data.remember_text().as_deref(), Some("Names"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_change_counts_after_two_equal_looks() {
        let at = |ms: u64, len: u64| {
            Some((
                SystemTime::UNIX_EPOCH
                    .checked_add(std::time::Duration::from_millis(ms))
                    .unwrap(),
                len,
            ))
        };
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut w = Watch::default();
        // The first one is read once too, in case it changed while loading.
        assert!(!w.look(a, at(1, 10)));
        assert!(w.look(a, at(1, 10)));
        w.applied();
        assert!(!w.look(a, at(1, 10)));
        // Saving in two steps.
        assert!(!w.look(a, at(2, 0)));
        assert!(!w.look(a, at(3, 12)));
        assert!(w.look(a, at(3, 12)));
        // Not applied yet (busy): asked again.
        assert!(w.look(a, at(3, 12)));
        w.applied();
        // Deleted.
        assert!(!w.look(a, None));
        assert!(w.look(a, None));
        w.applied();
        // Another assistant starts over.
        assert!(!w.look(b, None));
        assert!(w.look(b, None));
    }
}
