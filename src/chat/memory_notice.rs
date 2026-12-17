//! Memory notices in the chat: "Saved to memory: …" / "Forgotten: …" with
//! Undo. The notice is also the undo record: it lives in the chat's messages
//! (never on disk) and undoes exactly its own change, leaving later ones.

use crate::i18n::tf;
use crate::pet_data::{ChangeError, MemoryChange, MemoryChangeKind, PetData};

#[derive(Debug, Clone, PartialEq)]
pub enum NoticeState {
    /// Undo is offered.
    Active,
    Undone,
    UndoFailed(String),
    /// From a resumed conversation's transcript: shown without Undo.
    Past,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemoryNotice {
    pub change: MemoryChange,
    pub state: NoticeState,
}

impl MemoryNotice {
    pub fn new(change: MemoryChange) -> Self {
        Self {
            change,
            state: NoticeState::Active,
        }
    }

    /// "Saved to memory: <text>" / "Forgotten: <text>".
    pub fn text(&self) -> String {
        notice_text(self.change.kind, &self.change.line.text)
    }

    /// Reverts this change in `pet`'s memory file.
    pub fn undo_in(&mut self, pet: &PetData) {
        if self.state != NoticeState::Active {
            return;
        }
        self.state = match undo(pet, &self.change) {
            // Also when the line was already gone (or back): the file is as
            // it was before this change.
            Ok(_) => NoticeState::Undone,
            Err(e) => NoticeState::UndoFailed(e.to_string()),
        };
    }
}

pub fn notice_text(kind: MemoryChangeKind, text: &str) -> String {
    let key = match kind {
        MemoryChangeKind::Saved => "chat.memory.saved",
        MemoryChangeKind::Forgotten => "chat.memory.forgotten",
    };
    tf(key, &[("text", text)])
}

/// Reverts one change: removes a saved line, or puts a forgotten line back at
/// its old position with its original date. Returns whether the file changed.
pub fn undo(pet: &PetData, change: &MemoryChange) -> Result<bool, ChangeError> {
    pet.change_memory(|m| {
        let changed = match change.kind {
            MemoryChangeKind::Saved => m.remove_exact(&change.line),
            MemoryChangeKind::Forgotten => m.restore(change.line.clone(), change.position),
        };
        (changed, changed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet_data::tests::temp_root;
    use crate::pet_data::{Forgot, Memory};

    fn saved(pet: &PetData, fact: &str, date: &str) -> MemoryChange {
        let line = pet
            .change_memory(|m| {
                let l = m.remember(fact, date).unwrap();
                (l, true)
            })
            .unwrap();
        MemoryChange {
            pet: pet.id.clone(),
            kind: MemoryChangeKind::Saved,
            line,
            position: 0,
        }
    }

    fn texts(pet: &PetData) -> Vec<String> {
        pet.memory()
            .memory()
            .lines
            .into_iter()
            .map(|l| l.display())
            .collect()
    }

    #[test]
    fn undo_a_save() {
        let root = temp_root("undo-save");
        let pet = PetData::new(&root, "otto");
        let mut n = MemoryNotice::new(saved(&pet, "Likes tea", "2026-12-01"));
        assert!(n.text().contains("Likes tea"));
        n.undo_in(&pet);
        assert_eq!(n.state, NoticeState::Undone);
        assert!(texts(&pet).is_empty());
        // A second press does nothing.
        n.undo_in(&pet);
        assert_eq!(n.state, NoticeState::Undone);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn undo_a_forget_puts_the_line_back_with_its_date() {
        let root = temp_root("undo-forget");
        let pet = PetData::new(&root, "otto");
        pet.reset_memory(&Memory::parse(
            "- 2026-12-03 C\n- 2026-12-02 B\n- 2026-12-01 A\n",
        ))
        .unwrap();
        let change = pet
            .change_memory(|m| match m.forget("b") {
                Forgot::Removed { line, position } => (
                    MemoryChange {
                        pet: "otto".into(),
                        kind: MemoryChangeKind::Forgotten,
                        line,
                        position,
                    },
                    true,
                ),
                Forgot::NoMatch { .. } => panic!(),
            })
            .unwrap();
        assert_eq!(texts(&pet), ["2026-12-03 C", "2026-12-01 A"]);
        let mut n = MemoryNotice::new(change);
        n.undo_in(&pet);
        assert_eq!(n.state, NoticeState::Undone);
        assert_eq!(
            texts(&pet),
            ["2026-12-03 C", "2026-12-02 B", "2026-12-01 A"]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn undo_after_a_later_change_reverts_only_its_own() {
        let root = temp_root("undo-later");
        let pet = PetData::new(&root, "gesia");
        let mut first = MemoryNotice::new(saved(&pet, "Likes tea", "2026-12-01"));
        let second = MemoryNotice::new(saved(&pet, "Dog is Toto", "2026-12-02"));
        first.undo_in(&pet);
        assert_eq!(texts(&pet), ["2026-12-02 Dog is Toto"]);
        assert_eq!(second.state, NoticeState::Active);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn undo_on_an_unreadable_file_fails_and_keeps_it() {
        let root = temp_root("undo-bad");
        let pet = PetData::new(&root, "otto");
        let mut n = MemoryNotice::new(saved(&pet, "Likes tea", "2026-12-01"));
        std::fs::write(pet.memory_path(), [0xff, 0xfe]).unwrap();
        n.undo_in(&pet);
        assert!(matches!(n.state, NoticeState::UndoFailed(_)));
        assert_eq!(std::fs::read(pet.memory_path()).unwrap(), [0xff, 0xfe]);
        let _ = std::fs::remove_dir_all(root);
    }
}
