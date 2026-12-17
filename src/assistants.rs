//! Finding assistants: the ones that come with the program and the ones in the
//! user's folder, all of them codex-pet folders. Only reads `pet.json`; the
//! pictures are decoded when an assistant is chosen.

use crate::config::Config;
use crate::pet::{self, Manifest, Pet, PetError};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Came with the program.
    Bundled,
    /// In the user's assistants folder.
    UserFolder,
    /// Chosen by an earlier version from some other folder.
    Elsewhere,
}

/// An assistant of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub origin: Origin,
    pub dir: PathBuf,
    /// Id of its data folder: personality, memory and animation edits.
    pub data_id: String,
    pub name: String,
    /// Why it can't be chosen.
    pub problem: Option<PetError>,
}

impl Entry {
    pub fn folder_name(&self) -> String {
        folder_name(&self.dir)
    }
}

pub fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `%USERPROFILE%\.codex\pets`, where Codex keeps its pets.
pub fn default_user_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".codex")
        .join("pets")
}

pub fn user_dir(config: &Config) -> PathBuf {
    config
        .assistants_dir
        .clone()
        .unwrap_or_else(default_user_dir)
}

/// The folder of the assistant the settings point to.
pub fn chosen_dir(config: &Config) -> PathBuf {
    match &config.pet_dir {
        Some(dir) => dir.clone(),
        None => pet::bundled_dir().join(&config.bundled_pet),
    }
}

/// Whether the folder is itself an assistant, and not a folder of them.
pub fn is_assistant(dir: &Path) -> bool {
    dir.join("pet.json").is_file()
}

fn entry(origin: Origin, dir: PathBuf) -> Entry {
    let folder = folder_name(&dir);
    let manifest = Manifest::read(&dir);
    let (id, name) = match &manifest {
        Ok(m) => (
            m.id().unwrap_or(&folder),
            m.display_name().unwrap_or(&folder),
        ),
        Err(_) => (folder.as_str(), folder.as_str()),
    };
    let (data_id, name) = (crate::pet_data::normalize_id(id), name.to_string());
    let problem = match manifest {
        Ok(m) => (!dir.join(m.sheet()).is_file()).then(|| PetError::Missing(m.sheet().to_string())),
        Err(e) => Some(e),
    };
    Entry {
        origin,
        dir,
        data_id,
        name,
        problem,
    }
}

/// The assistants in the direct subfolders of `dir`, by name.
pub fn scan_folder(origin: Origin, dir: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| is_assistant(p))
        .map(|p| entry(origin, p))
        .collect();
    out.sort_by_key(|e| (e.name.to_lowercase(), e.folder_name()));
    out
}

/// Every assistant: the bundled ones (the default one first), the user's, and
/// the `chosen` one if it is in neither folder.
pub fn scan(bundled: &Path, user: &Path, chosen: Option<&Path>) -> Vec<Entry> {
    let mut out = scan_folder(Origin::Bundled, bundled);
    out.sort_by_key(|e| e.folder_name() != pet::DEFAULT_BUNDLED);
    out.extend(scan_folder(Origin::UserFolder, user));
    if let Some(dir) = chosen {
        match out.iter_mut().find(|e| same_folder(&e.dir, dir)) {
            // As the settings spell it, so it is recognised as the chosen one.
            Some(e) => e.dir = dir.to_path_buf(),
            None if is_assistant(dir) => out.push(entry(Origin::Elsewhere, dir.to_path_buf())),
            None => {}
        }
    }
    out
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
        || match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
}

/// The chosen assistant can't be loaded, and the default one stands in for it.
#[derive(Debug, Clone, PartialEq)]
pub struct StandIn {
    pub missing: PathBuf,
    pub why: PetError,
}

/// Loads `chosen`. If that fails: the default assistant, or as a last resort
/// the copy inside the program. The settings don't change, so the chosen one
/// comes back when its folder does.
pub fn load(chosen: &Path, default: &Path) -> (Pet, Option<StandIn>) {
    let why = match Pet::load_dir(chosen) {
        Ok(pet) => return (pet, None),
        Err(why) => why,
    };
    let pet = Pet::load_dir(default).unwrap_or_else(|_| Pet::built_in());
    let missing = chosen.to_path_buf();
    (pet, Some(StandIn { missing, why }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("botcito-test-assistants-{}", fastrand::u64(..)))
    }

    fn put(dir: &Path, json: &str, sheet: bool) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("pet.json"), json).unwrap();
        if sheet {
            std::fs::write(dir.join("spritesheet.webp"), "x").unwrap();
        }
        dir.to_path_buf()
    }

    fn json(id: &str, name: &str) -> String {
        format!(r#"{{"id":"{id}","displayName":"{name}"}}"#)
    }

    fn list(entries: &[Entry]) -> Vec<(Origin, String, String)> {
        entries
            .iter()
            .map(|e| (e.origin, e.name.clone(), e.folder_name()))
            .collect()
    }

    #[test]
    fn the_bundled_folder_names_are_their_ids() {
        let all = scan(&pet::bundled_dir(), &temp(), None);
        assert_eq!(all[0].folder_name(), pet::DEFAULT_BUNDLED);
        assert!(all.len() >= 2);
        for e in &all {
            assert_eq!(e.problem, None);
            assert_eq!(e.data_id, e.folder_name());
        }
    }

    #[test]
    fn both_folders_make_one_list() {
        let root = temp();
        let (bundled, user) = (root.join("bundled"), root.join("user"));
        // Missing folders are empty ones.
        assert_eq!(scan(&bundled, &user, None), []);
        put(&bundled.join("gesia"), &json("gesia", "Gesia"), true);
        put(&bundled.join("otto"), &json("otto", "Otto"), true);
        std::fs::create_dir_all(&user).unwrap();
        assert_eq!(scan(&bundled, &user, None).len(), 2);
        put(&user.join("zz"), &json("luna", "luna"), true);
        put(&user.join("b"), &json("OTTO", "Otto"), true);
        put(&user.join("a"), &json("otto", "Otto"), true);
        // Not assistants: a file, a folder without pet.json, and our own.
        std::fs::write(user.join("pet.json.txt"), "x").unwrap();
        std::fs::create_dir_all(user.join("empty")).unwrap();
        put(&user.join(".botcito-backups"), &json("x", "X"), true);
        let all = scan(&bundled, &user, None);
        let of = |o, name: &str, folder: &str| (o, name.to_string(), folder.to_string());
        assert_eq!(
            list(&all),
            [
                of(Origin::Bundled, "Otto", "otto"),
                of(Origin::Bundled, "Gesia", "gesia"),
                of(Origin::UserFolder, "luna", "zz"),
                of(Origin::UserFolder, "Otto", "a"),
                of(Origin::UserFolder, "Otto", "b"),
            ]
        );
        // The three share their data.
        assert_eq!(all.iter().filter(|e| e.data_id == "otto").count(), 3);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn broken_ones_are_listed_with_the_reason() {
        let root = temp();
        put(&root.join("bad"), "{oops", true);
        put(&root.join("nosheet"), &json("n", "N"), false);
        put(&root.join("good"), r#"{"description":"no id"}"#, true);
        let all = scan_folder(Origin::UserFolder, &root);
        assert!(matches!(all[0].problem, Some(PetError::Json { .. })));
        assert_eq!((all[1].name.as_str(), &all[1].problem), ("good", &None));
        assert!(
            matches!(&all[2].problem, Some(PetError::Missing(f)) if f.ends_with("spritesheet.webp"))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_chosen_one_is_listed_wherever_it_is() {
        let root = temp();
        let user = root.join("user");
        let inside = put(&user.join("luna"), &json("luna", "Luna"), true);
        let outside = put(
            &root.join("other").join("mine"),
            &json("mine", "Mine"),
            true,
        );
        assert_eq!(scan(&root, &user, Some(&inside)).len(), 1);
        // The same folder spelled in another way.
        let dotted = user.join("..").join("user").join("luna");
        let all = scan(&root, &user, Some(&dotted));
        assert_eq!((all.len(), &all[0].dir), (1, &dotted));
        let all = scan(&root, &user, Some(&outside));
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].origin, Origin::Elsewhere);
        // Gone: not in the list.
        assert_eq!(scan(&root, &user, Some(&root.join("gone"))).len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_settings_point_to_a_folder() {
        let mut c = Config::default();
        assert_eq!(chosen_dir(&c), pet::bundled_dir().join("otto"));
        c.bundled_pet = "gesia".into();
        assert_eq!(chosen_dir(&c), pet::bundled_dir().join("gesia"));
        c.pet_dir = Some("D:\\pets\\mine".into());
        assert_eq!(chosen_dir(&c), Path::new("D:\\pets\\mine"));
        assert!(user_dir(&c).ends_with(".codex\\pets"));
        c.assistants_dir = Some("D:\\pets".into());
        assert_eq!(user_dir(&c), Path::new("D:\\pets"));
    }

    #[test]
    fn the_default_stands_in_until_the_chosen_one_is_back() {
        let root = temp();
        let mine = root.join("mine");
        let default = pet::bundled_dir().join("otto");
        let (pet, stand_in) = load(&mine, &default);
        assert_eq!(pet.id, "otto");
        let stand_in = stand_in.unwrap();
        assert_eq!(stand_in.missing, mine);
        assert!(matches!(stand_in.why, PetError::Missing(_)));
        // Not even the bundled folder: the copy inside the program.
        assert_eq!(load(&mine, &root.join("none")).0.id, "otto");
        // It is back.
        put(&mine, &json("mine", "Mine"), false);
        std::fs::copy(
            default.join("spritesheet.webp"),
            mine.join("spritesheet.webp"),
        )
        .unwrap();
        let (pet, stand_in) = load(&mine, &default);
        assert_eq!((pet.id.as_str(), stand_in), ("mine", None));
        let _ = std::fs::remove_dir_all(root);
    }
}
