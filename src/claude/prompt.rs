//! The text appended to Claude Code's system prompt for a pet conversation,
//! built at every process start from the locale texts and the pet's files,
//! and the `run\` folder that holds it while the process runs.
//! See `openspec/changes/pet-personality-memory/design.md` (decisions 1 and 4).

use crate::i18n::{t, tf};
use crate::pet_data::{Memory, PetData};
use std::io;
use std::path::{Path, PathBuf};

/// What the prompt is built from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PromptParts {
    pub pet_name: String,
    pub personality: String,
    pub remember: Option<String>,
    pub memory: Memory,
    /// Memory is read-only: the read-only text replaces the memory rules.
    pub temporary: bool,
}

impl PromptParts {
    /// Reads the pet's current files; `seed` is used when it has no saved
    /// personality. An unreadable memory file counts as empty.
    pub fn read(pet: &PetData, pet_name: &str, seed: &str, temporary: bool) -> Self {
        Self {
            pet_name: pet_name.to_string(),
            personality: pet.personality().unwrap_or_else(|| seed.to_string()),
            remember: pet.remember_text(),
            memory: pet.memory().memory(),
            temporary,
        }
    }
}

/// The appended prompt: base text, personality, name, memory rules (or the
/// read-only text), "what to remember", and the capped memory.
pub fn build(p: &PromptParts) -> String {
    let mut out = Vec::new();
    out.push(t("chat.persona"));
    let personality = p.personality.trim();
    if !personality.is_empty() {
        out.push(format!("{}\n{personality}", t("chat.prompt.personality")));
    }
    // After the personality, so a renamed pet uses its current name.
    out.push(tf("chat.prompt.name", &[("pet", &p.pet_name)]));
    out.push(t(if p.temporary {
        "chat.memory.read_only"
    } else {
        "chat.memory.rules"
    }));
    if let Some(r) = p
        .remember
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        out.push(format!("{}\n{r}", t("chat.prompt.remember")));
    }
    let (lines, left) = p.memory.loaded();
    let mut memory = t("chat.prompt.memory");
    if lines.is_empty() && left == 0 {
        memory.push('\n');
        memory.push_str(&t("chat.prompt.memory_empty"));
    }
    for l in lines {
        memory.push_str("\n- ");
        memory.push_str(&l.display());
    }
    if left > 0 {
        memory.push('\n');
        memory.push_str(&tf("chat.prompt.memory_more", &[("n", &left.to_string())]));
    }
    out.push(memory);
    out.join("\n\n") + "\n"
}

/// `%APPDATA%\botcito\run`: files that live only while a `claude` process runs.
pub fn default_run_dir() -> PathBuf {
    crate::config::Config::dir().join("run")
}

/// A file in `run\` that is removed when dropped (when the process ends).
#[derive(Debug)]
pub struct RunFile {
    path: PathBuf,
}

impl RunFile {
    pub fn write(dir: &Path, name: &str, contents: &str) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(name);
        std::fs::write(&path, contents)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for RunFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Removes files left in `run\` by a run that did not end cleanly. Botcito
/// runs as a single instance, so at startup none of them is in use.
pub fn clean_stale(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".prompt.md") || name.ends_with(".mcp.json") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet_data::MemoryLine;

    fn parts() -> PromptParts {
        PromptParts {
            pet_name: "Otto".into(),
            personality: "Calm and precise.".into(),
            remember: Some("Project names".into()),
            memory: Memory::parse("- 2026-12-02 Likes tea\n- 2026-12-01 Dog is Toto\n"),
            temporary: false,
        }
    }

    #[test]
    fn sections_come_in_order() {
        let p = build(&parts());
        let at = |s: &str| p.find(s).unwrap_or_else(|| panic!("missing {s}"));
        assert!(p.starts_with(&t("chat.persona")));
        assert!(at("Calm and precise.") < at(&tf("chat.prompt.name", &[("pet", "Otto")])));
        assert!(at("Otto") < at(&t("chat.memory.rules")));
        assert!(at(&t("chat.memory.rules")) < at("Project names"));
        assert!(at("Project names") < at("- 2026-12-02 Likes tea"));
        assert!(at("- 2026-12-02 Likes tea") < at("- 2026-12-01 Dog is Toto"));
        assert!(!p.contains(&t("chat.memory.read_only")));
        assert!(!p.contains(&t("chat.prompt.memory_empty")));
    }

    #[test]
    fn temporary_gets_the_read_only_text_and_still_reads_memory() {
        let p = build(&PromptParts {
            temporary: true,
            ..parts()
        });
        assert!(p.contains(&t("chat.memory.read_only")));
        assert!(!p.contains(&t("chat.memory.rules")));
        assert!(p.contains("- 2026-12-02 Likes tea"));
    }

    #[test]
    fn empty_parts_say_memory_is_empty() {
        let p = build(&PromptParts {
            pet_name: "Gesia".into(),
            ..Default::default()
        });
        assert!(p.contains(&t("chat.prompt.memory_empty")));
        assert!(!p.contains(&t("chat.prompt.personality")));
        assert!(!p.contains(&t("chat.prompt.remember")));
    }

    #[test]
    fn memory_is_capped_at_100_lines_with_a_note() {
        let mut memory = Memory::default();
        for i in 0..150 {
            memory.lines.push(MemoryLine {
                date: "2026-12-01".into(),
                text: format!("fact number {i}"),
            });
        }
        let p = build(&PromptParts { memory, ..parts() });
        assert!(p.contains("fact number 99\n"));
        assert!(!p.contains("fact number 100\n"));
        assert!(p.contains(&tf("chat.prompt.memory_more", &[("n", "50")])));
    }

    #[test]
    fn memory_is_capped_at_8000_characters() {
        let mut memory = Memory::default();
        for i in 0..40 {
            memory.lines.push(MemoryLine {
                date: "2026-12-01".into(),
                text: format!("{i:03} {}", "x".repeat(290)),
            });
        }
        let p = build(&PromptParts { memory, ..parts() });
        let memory_part = &p[p.find("- 2026-12-01 000").unwrap()..];
        let loaded = memory_part.matches("- 2026-12-01 ").count();
        assert!(loaded < 40);
        assert!(memory_part.chars().count() < 8_200);
        let more = (40 - loaded).to_string();
        assert!(p.contains(&tf("chat.prompt.memory_more", &[("n", &more)])));
    }

    #[test]
    fn reads_the_pet_files_with_seed_fallback() {
        let root = crate::pet_data::tests::temp_root("prompt");
        let pet = PetData::new(&root, "otto");
        let p = PromptParts::read(&pet, "Otto", "Seed text", true);
        assert_eq!(p.personality, "Seed text");
        assert!(p.memory.is_empty() && p.temporary);
        pet.set_personality(Some("Edited")).unwrap();
        assert_eq!(
            PromptParts::read(&pet, "Otto", "Seed text", false).personality,
            "Edited"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn run_files_are_removed_on_drop_and_stale_ones_at_startup() {
        let dir = std::env::temp_dir().join(format!("botcito-test-run-{}", fastrand::u64(..)));
        let f = RunFile::write(&dir, "a.prompt.md", "x").unwrap();
        let path = f.path().to_path_buf();
        assert!(path.exists());
        drop(f);
        assert!(!path.exists());
        std::fs::write(dir.join("old.prompt.md"), "x").unwrap();
        std::fs::write(dir.join("old.mcp.json"), "x").unwrap();
        std::fs::write(dir.join("keep.txt"), "x").unwrap();
        clean_stale(&dir);
        assert!(!dir.join("old.prompt.md").exists());
        assert!(!dir.join("old.mcp.json").exists());
        assert!(dir.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
