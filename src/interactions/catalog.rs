//! Finding plugins: the ones that come with the program and the ones in the
//! user's folder, all of them read in the same way. Nothing of a plugin runs
//! here. See design D6 of `openspec/changes/interaction-plugins`.

use super::manifest::{MAX_MANIFEST, Manifest, ManifestError};
use super::{Code, CodeProblem, Failure, MAX_CODE};
use crate::assistants::folder_name;
use crate::config::Config;
use crate::i18n::Message;
use crate::recipes::PluginAction;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const FOLDER: &str = "action-plugins";
const MANIFEST: &str = "plugin.json";
const CODE: &str = "plugin.wasm";

/// The folder of the bundled plugins, next to the program.
pub fn bundled_dir() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let dir = exe.and_then(|p| p.parent().map(Path::to_path_buf));
    dir.unwrap_or_default().join(FOLDER)
}

/// The folder of the user's plugins.
pub fn user_dir() -> PathBuf {
    Config::dir().join(FOLDER)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Came with the program.
    Bundled,
    /// From the user's folder.
    External,
}

/// Why a plugin can't be used.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    Manifest(ManifestError),
    Code(CodeProblem),
    NoCode,
    TooBig {
        file: &'static str,
        max: u64,
    },
    Unreadable {
        file: &'static str,
        error: String,
    },
    /// A plugin found before has the same id.
    Duplicate(String),
    /// An animation action that a plugin found before brings with other frames.
    ActionInUse(String),
}

impl Problem {
    pub fn message(&self) -> Message {
        match self {
            Problem::Manifest(e) => e.message(),
            Problem::Code(e) => e.message(),
            Problem::NoCode => Message::new("plugin_error.no_code"),
            Problem::TooBig { file, max } => Message::new("plugin_error.too_big")
                .arg("file", file)
                .arg("max", format!("{} KB", max >> 10)),
            Problem::Unreadable { file, error } => Message::new("plugin_error.unreadable")
                .arg("file", file)
                .arg("error", error),
            Problem::Duplicate(id) => Message::new("plugin_error.duplicate").arg("id", id),
            Problem::ActionInUse(name) => {
                Message::new("plugin_error.action_in_use").arg("name", name)
            }
        }
    }
}

/// Date and size of both files; `None` for one that is not there.
type Stamp = [Option<(SystemTime, u64)>; 2];

fn stamp(dir: &Path) -> Stamp {
    [MANIFEST, CODE].map(|name| {
        let meta = std::fs::metadata(dir.join(name)).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    })
}

/// A plugin that was found, good or not.
#[derive(Clone)]
pub struct Plugin {
    pub origin: Origin,
    pub dir: PathBuf,
    stamp: Stamp,
    /// `None` if its `plugin.json` can't be read.
    pub manifest: Option<Manifest>,
    code: Option<Code>,
    /// What is wrong with its own files.
    own_problem: Option<Problem>,
    /// What it has in common with a plugin found before.
    clash: Option<Problem>,
    /// Why it was stopped. It does not start again until the user asks for it
    /// or its files change.
    pub failed: Option<Failure>,
}

impl Plugin {
    fn read(origin: Origin, dir: PathBuf) -> Plugin {
        let mut plugin = Plugin {
            origin,
            stamp: stamp(&dir),
            dir,
            manifest: None,
            code: None,
            own_problem: None,
            clash: None,
            failed: None,
        };
        plugin.own_problem = plugin.read_files().err();
        plugin
    }

    fn read_files(&mut self) -> Result<(), Problem> {
        let text = read_file(&self.dir, MANIFEST, MAX_MANIFEST)?.unwrap_or_default();
        let text = String::from_utf8(text).map_err(|e| Problem::Unreadable {
            file: MANIFEST,
            error: e.utf8_error().to_string(),
        })?;
        self.manifest = Some(Manifest::parse(&text).map_err(Problem::Manifest)?);
        let wasm = read_file(&self.dir, CODE, MAX_CODE)?.ok_or(Problem::NoCode)?;
        self.code = Some(Code::check(&wasm).map_err(Problem::Code)?);
        Ok(())
    }

    /// The same folder, with the same files in it.
    pub fn same_files(&self, other: &Plugin) -> bool {
        self.dir == other.dir && self.origin == other.origin && self.stamp == other.stamp
    }

    pub fn id(&self) -> Option<&str> {
        self.manifest.as_ref().map(|m| m.id.as_str())
    }

    /// In the language of the UI.
    pub fn name(&self) -> String {
        match &self.manifest {
            Some(m) => m.name.text(),
            None => folder_name(&self.dir),
        }
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.own_problem.as_ref().or(self.clash.as_ref())
    }

    /// What is needed to start it, if it can.
    pub fn ready(&self) -> Option<(&Manifest, &Code)> {
        if self.problem().is_some() || self.failed.is_some() {
            return None;
        }
        self.manifest.as_ref().zip(self.code.as_ref())
    }
}

/// `None` if the file is not there.
fn read_file(dir: &Path, file: &'static str, max: u64) -> Result<Option<Vec<u8>>, Problem> {
    let path = dir.join(file);
    let error = |e: std::io::Error| Problem::Unreadable {
        file,
        error: e.to_string(),
    };
    match std::fs::metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(error(e)),
        Ok(meta) if meta.len() > max => return Err(Problem::TooBig { file, max }),
        Ok(_) => {}
    }
    std::fs::read(&path).map(Some).map_err(error)
}

/// The folders with a plugin directly inside `dir`, by name.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| p.join(MANIFEST).is_file())
        .collect();
    out.sort_by_key(|p| folder_name(p).to_lowercase());
    out
}

/// Every plugin: the bundled ones first. The ones in `known` whose files did
/// not change are not read again.
pub fn scan(bundled: &Path, user: &Path, known: &[Plugin]) -> Vec<Plugin> {
    let of = |origin: Origin, dir: &Path| {
        folders(dir)
            .into_iter()
            .map(move |dir| {
                let same = known.iter().find(|p| p.dir == dir && p.origin == origin);
                match same.filter(|p| p.stamp == stamp(&dir)) {
                    Some(p) => p.clone(),
                    None => Plugin::read(origin, dir),
                }
            })
            .collect::<Vec<_>>()
    };
    let mut out = of(Origin::Bundled, bundled);
    out.extend(of(Origin::External, user));
    find_clashes(&mut out);
    out
}

/// The first one with an id keeps it, also if it can't be used: an external
/// plugin never takes the place of a bundled one.
fn find_clashes(all: &mut [Plugin]) {
    let mut ids: Vec<String> = Vec::new();
    let mut actions: Vec<PluginAction> = Vec::new();
    for p in all {
        p.clash = None;
        let Some(m) = &p.manifest else { continue };
        if ids.contains(&m.id) {
            p.clash = Some(Problem::Duplicate(m.id.clone()));
            continue;
        }
        ids.push(m.id.clone());
        if p.own_problem.is_some() {
            continue;
        }
        let other = |a: &&PluginAction| actions.iter().any(|b| b.name == a.name && b != *a);
        if let Some(a) = m.actions.iter().find(other) {
            p.clash = Some(Problem::ActionInUse(a.name.clone()));
            continue;
        }
        for a in &m.actions {
            if !actions.contains(a) {
                actions.push(a.clone());
            }
        }
    }
}

/// The animation actions of the plugins that can be used.
pub fn actions(all: &[Plugin]) -> Vec<PluginAction> {
    let mut out: Vec<PluginAction> = Vec::new();
    let good = all.iter().filter(|p| p.problem().is_none());
    for a in good
        .flat_map(|p| p.manifest.iter())
        .flat_map(|m| &m.actions)
    {
        if !out.contains(a) {
            out.push(a.clone());
        }
    }
    out
}

/// The plugin with that id that is in use, good or not.
pub fn find<'a>(all: &'a [Plugin], id: &str) -> Option<&'a Plugin> {
    all.iter().find(|p| p.id() == Some(id))
}

/// Whether the files of the plugin with that id are not the ones that were
/// read, or there is no such plugin yet.
pub fn outdated(all: &[Plugin], id: &str) -> bool {
    find(all, id).is_none_or(|p| p.stamp != stamp(&p.dir))
}

#[cfg(test)]
mod tests {
    use super::super::runtime::tests::wat;
    use super::*;
    use serde_json::{Value, json};

    struct Folders {
        root: PathBuf,
        bundled: PathBuf,
        user: PathBuf,
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn temp() -> Folders {
        let root = std::env::temp_dir().join(format!("botcito-test-plugins-{}", fastrand::u64(..)));
        Folders {
            bundled: root.join("bundled"),
            user: root.join("user"),
            root,
        }
    }

    fn json_of(id: &str) -> Value {
        json!({ "api": 1, "id": id, "version": "1", "author": "a", "name": { "en": id } })
    }

    fn put(dir: &Path, folder: &str, manifest: &str, wasm: Option<&[u8]>) -> PathBuf {
        let dir = dir.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
        if let Some(wasm) = wasm {
            std::fs::write(dir.join(CODE), wasm).unwrap();
        }
        dir
    }

    fn good(dir: &Path, id: &str) -> PathBuf {
        put(dir, id, &json_of(id).to_string(), Some(&wat(&[])))
    }

    fn names(all: &[Plugin]) -> Vec<(String, bool)> {
        all.iter()
            .map(|p| (folder_name(&p.dir), p.ready().is_some()))
            .collect()
    }

    #[test]
    fn both_folders_make_one_list_and_external_ones_can_be_used_at_once() {
        let f = temp();
        assert!(scan(&f.bundled, &f.user, &[]).is_empty(), "no folders");
        for id in ["b-two", "a-one"] {
            good(&f.bundled, id);
        }
        good(&f.user, "a-mine");
        // Neither a plugin, nor hidden, nor deeper.
        std::fs::create_dir_all(f.user.join("notes")).unwrap();
        good(&f.user, ".git");
        good(&f.user.join("notes"), "deep");
        let all = scan(&f.bundled, &f.user, &[]);
        let expected = ["a-one", "b-two", "a-mine"].map(|n| (n.to_string(), true));
        assert_eq!(names(&all), expected);
        let origins: Vec<Origin> = all.iter().map(|p| p.origin).collect();
        assert_eq!(
            origins,
            [Origin::Bundled, Origin::Bundled, Origin::External]
        );
        assert_eq!(find(&all, "a-mine").unwrap().name(), "a-mine");
    }

    #[test]
    fn each_thing_that_can_be_wrong_is_told_and_spoils_nothing_else() {
        let f = temp();
        good(&f.bundled, "fine");
        let with = |change: fn(&mut Value)| {
            let mut v = json_of("x");
            change(&mut v);
            v.to_string()
        };
        let code = wat(&[]);
        let import = wat(&[("import", r#"(import "env" "f" (func))"#)]);
        let no_tick = wat(&[("tick", "")]);
        let big = vec![0; MAX_CODE as usize + 1];
        let cases: Vec<(&str, String, Option<&[u8]>, Problem)> = vec![
            (
                "newer",
                with(|v| v["api"] = json!(2)),
                Some(&code),
                Problem::Manifest(ManifestError::Newer),
            ),
            (
                "older",
                with(|v| v["api"] = json!(0)),
                Some(&code),
                Problem::Manifest(ManifestError::Older),
            ),
            (
                "broken-json",
                "{".into(),
                Some(&code),
                Problem::Manifest(ManifestError::Json { line: 1, column: 1 }),
            ),
            (
                "no-author",
                with(|v| v["author"] = json!(null)),
                Some(&code),
                Problem::Manifest(ManifestError::Field("author".into())),
            ),
            (
                "no-code",
                with(|v| v["id"] = json!("no-code")),
                None,
                Problem::NoCode,
            ),
            (
                "import",
                with(|v| v["id"] = json!("import")),
                Some(&import),
                Problem::Code(CodeProblem::Imports("env.f".into())),
            ),
            (
                "no-tick",
                with(|v| v["id"] = json!("no-tick")),
                Some(&no_tick),
                Problem::Code(CodeProblem::Missing("botcito_tick")),
            ),
            (
                "too-big",
                with(|v| v["id"] = json!("too-big")),
                Some(&big),
                Problem::TooBig {
                    file: CODE,
                    max: MAX_CODE,
                },
            ),
        ];
        for (folder, manifest, wasm, _) in &cases {
            put(&f.user, folder, manifest, *wasm);
        }
        put(
            &f.user,
            "cut",
            &with(|v| v["id"] = json!("cut")),
            Some(&code[..code.len() - 7]),
        );
        let all = scan(&f.bundled, &f.user, &[]);
        assert_eq!(all.len(), cases.len() + 2);
        for (folder, _, _, problem) in &cases {
            let p = all.iter().find(|p| folder_name(&p.dir) == *folder);
            let p = p.unwrap();
            assert_eq!(p.problem(), Some(problem), "{folder}");
            assert!(p.ready().is_none() && !p.name().is_empty());
        }
        let cut = find(&all, "cut").unwrap();
        assert!(matches!(
            cut.problem(),
            Some(Problem::Code(CodeProblem::Invalid(_)))
        ));
        assert!(find(&all, "fine").unwrap().ready().is_some());
    }

    #[test]
    fn the_first_one_with_an_id_keeps_it() {
        let f = temp();
        // The bundled one is broken, and still nobody takes its place.
        put(
            &f.bundled,
            "slingshot",
            &json_of("slingshot").to_string(),
            None,
        );
        put(
            &f.user,
            "better",
            &json_of("slingshot").to_string(),
            Some(&wat(&[])),
        );
        let all = scan(&f.bundled, &f.user, &[]);
        assert_eq!(all[0].problem(), Some(&Problem::NoCode));
        let duplicate = Problem::Duplicate("slingshot".into());
        assert_eq!(all[1].problem(), Some(&duplicate));
        assert!(find(&all, "slingshot").unwrap().ready().is_none());
    }

    #[test]
    fn actions_can_be_shared_but_not_changed() {
        let f = temp();
        let with = |id: &str, ms: u64| {
            let mut v = json_of(id);
            v["actions"] = json!({ "spin": { "row": "jumping", "loop": [[1, ms]] } });
            v.to_string()
        };
        let code = wat(&[]);
        put(&f.bundled, "a", &with("a", 100), Some(&code));
        put(&f.user, "copy", &with("copy", 100), Some(&code));
        put(&f.user, "other", &with("other", 200), Some(&code));
        let all = scan(&f.bundled, &f.user, &[]);
        assert_eq!(all[0].problem(), None);
        assert_eq!(all[1].problem(), None);
        let in_use = Problem::ActionInUse("spin".into());
        assert_eq!(all[2].problem(), Some(&in_use));
        assert_eq!(actions(&all).len(), 1);
    }

    #[test]
    fn files_that_change_are_read_again_and_a_failure_is_forgotten() {
        let f = temp();
        let dir = good(&f.user, "mine");
        let mut all = scan(&f.bundled, &f.user, &[]);
        assert!(!outdated(&all, "mine") && outdated(&all, "other"));
        all[0].failed = Some(Failure::TooSlow);
        // The same files: still failed.
        let mut all = scan(&f.bundled, &f.user, &all);
        assert!(all[0].failed.is_some() && all[0].ready().is_none());
        assert!(all[0].problem().is_none(), "its animations are still known");
        let mut v = json_of("mine");
        v["version"] = json!("1.0.1");
        std::fs::write(dir.join(MANIFEST), v.to_string()).unwrap();
        assert!(outdated(&all, "mine"));
        all = scan(&f.bundled, &f.user, &all);
        assert!(all[0].ready().is_some());
        assert_eq!(all[0].manifest.as_ref().unwrap().version, "1.0.1");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(outdated(&all, "mine"));
        assert!(scan(&f.bundled, &f.user, &all).is_empty());
    }

    #[test]
    fn every_problem_has_a_text_in_every_language() {
        for p in [
            Problem::NoCode,
            Problem::TooBig { file: "x", max: 1 },
            Problem::Unreadable {
                file: "x",
                error: "e".into(),
            },
            Problem::Duplicate("x".into()),
            Problem::ActionInUse("x".into()),
        ] {
            p.message().check_in_every_language();
        }
    }
}
