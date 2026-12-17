//! Botcito's own slash commands for the pet's memory: `/recordar` and
//! `/olvidar` (Spanish), `/remember` and `/forget` (English). All four work
//! in any UI language; the "/" list shows the pair for the current one. They
//! are handled in the chat and never sent to Claude.

use super::agent::CommandInfo;
use crate::i18n::{t, tf};
use crate::pet_data::{
    ChangeError, Forgot, MemoryChange, MemoryChangeKind, MemoryLine, PetData, Refusal,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryCommand {
    Remember(String),
    Forget(String),
}

const REMEMBER: [&str; 2] = ["recordar", "remember"];
const FORGET: [&str; 2] = ["olvidar", "forget"];

/// The memory command in `text`, if it is one.
pub fn parse(text: &str) -> Option<MemoryCommand> {
    let rest = text.trim().strip_prefix('/')?;
    let (name, arg) = match rest.find(char::is_whitespace) {
        Some(i) => (&rest[..i], rest[i..].trim()),
        None => (rest, ""),
    };
    let name = name.to_lowercase();
    if REMEMBER.contains(&name.as_str()) {
        Some(MemoryCommand::Remember(arg.to_string()))
    } else if FORGET.contains(&name.as_str()) {
        Some(MemoryCommand::Forget(arg.to_string()))
    } else {
        None
    }
}

/// Whether `name` (without `/`) is one of Botcito's memory commands; a CLI
/// command with the same name is hidden, Botcito's wins.
pub fn is_local(name: &str) -> bool {
    let n = name.to_lowercase();
    REMEMBER.contains(&n.as_str()) || FORGET.contains(&n.as_str())
}

/// The pair shown in the "/" list, in the UI language.
pub fn list(pet_name: &str) -> Vec<CommandInfo> {
    let names = t("chat.slash.memory_names");
    let mut it = names.split(',').map(str::trim);
    let remember = it.next().unwrap_or("remember").to_string();
    let forget = it.next().unwrap_or("forget").to_string();
    vec![
        CommandInfo {
            name: remember,
            description: tf("chat.slash.remember", &[("pet", pet_name)]),
            argument_hint: t("chat.slash.memory_hint"),
        },
        CommandInfo {
            name: forget,
            description: tf("chat.slash.forget", &[("pet", pet_name)]),
            argument_hint: t("chat.slash.memory_hint"),
        },
    ]
}

/// What running a command produced: a change (shown as a notice with Undo)
/// or a note.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Changed(MemoryChange),
    Note(String),
}

/// Runs a memory command on `pet`'s memory. Temporary conversations never
/// change memory.
pub fn run(cmd: &MemoryCommand, pet: &PetData, temporary: bool, today: &str) -> Outcome {
    if temporary {
        return Outcome::Note(t("chat.memory.temporary"));
    }
    match cmd {
        MemoryCommand::Remember(fact) | MemoryCommand::Forget(fact) if fact.trim().is_empty() => {
            Outcome::Note(t("chat.memory.usage"))
        }
        MemoryCommand::Remember(fact) => {
            let r = pet.change_memory(|m| {
                let r = m.remember(fact, today);
                let ok = r.is_ok();
                (r, ok)
            });
            match r {
                Ok(Ok(line)) => Outcome::Changed(change(pet, MemoryChangeKind::Saved, line, 0)),
                Ok(Err(refusal)) => Outcome::Note(refusal_note(&refusal)),
                Err(e) => Outcome::Note(error_note(&e)),
            }
        }
        MemoryCommand::Forget(fact) => {
            let r = pet.change_memory(|m| {
                let f = m.forget(fact);
                let ok = matches!(f, Forgot::Removed { .. });
                (f, ok)
            });
            match r {
                Ok(Forgot::Removed { line, position }) => {
                    Outcome::Changed(change(pet, MemoryChangeKind::Forgotten, line, position))
                }
                Ok(Forgot::NoMatch { close }) if close.is_empty() => {
                    Outcome::Note(t("chat.memory.no_match"))
                }
                Ok(Forgot::NoMatch { close }) => {
                    let mut s = t("chat.memory.no_match_close");
                    for l in close {
                        s.push_str("\n- ");
                        s.push_str(&l.text);
                    }
                    Outcome::Note(s)
                }
                Err(e) => Outcome::Note(error_note(&e)),
            }
        }
    }
}

fn change(
    pet: &PetData,
    kind: MemoryChangeKind,
    line: MemoryLine,
    position: usize,
) -> MemoryChange {
    MemoryChange {
        pet: pet.id.clone(),
        kind,
        line,
        position,
    }
}

fn refusal_note(r: &Refusal) -> String {
    t(match r {
        Refusal::Empty => "chat.memory.usage",
        Refusal::TooLong => "chat.memory.refused.too_long",
        Refusal::MultiLine => "chat.memory.refused.multi_line",
        Refusal::Secret => "chat.memory.refused.secret",
        Refusal::Duplicate => "chat.memory.refused.duplicate",
    })
}

fn error_note(e: &ChangeError) -> String {
    match e {
        ChangeError::Unreadable => t("chat.memory.unreadable"),
        ChangeError::Io(e) => tf("chat.memory.write_failed", &[("error", &e.to_string())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet_data::tests::temp_root;

    #[test]
    fn parses_all_four_names_in_any_case() {
        assert_eq!(
            parse("/recordar mi perro se llama Toto"),
            Some(MemoryCommand::Remember("mi perro se llama Toto".into()))
        );
        assert_eq!(
            parse("  /Remember   likes tea "),
            Some(MemoryCommand::Remember("likes tea".into()))
        );
        assert_eq!(parse("/olvidar x"), Some(MemoryCommand::Forget("x".into())));
        assert_eq!(parse("/forget"), Some(MemoryCommand::Forget(String::new())));
        assert_eq!(parse("/recordarme x"), None);
        assert_eq!(parse("recordar x"), None);
        assert_eq!(parse("/context"), None);
        assert!(is_local("Forget") && !is_local("context"));
    }

    #[test]
    fn list_has_two_localized_commands() {
        let l = list("Otto");
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|c| is_local(&c.name)));
        assert!(l[0].description.contains("Otto"));
    }

    #[test]
    fn remember_and_forget_by_command() {
        let root = temp_root("cmd");
        let pet = PetData::new(&root, "otto");
        let r = run(
            &parse("/recordar mi perro se llama Toto").unwrap(),
            &pet,
            false,
            "2026-12-17",
        );
        let Outcome::Changed(c) = r else { panic!() };
        assert_eq!(c.kind, MemoryChangeKind::Saved);
        assert_eq!(c.line.display(), "2026-12-17 mi perro se llama Toto");
        // Duplicate: a note, nothing new.
        let r = run(
            &parse("/remember Mi perro  se llama TOTO").unwrap(),
            &pet,
            false,
            "2026-12-18",
        );
        assert_eq!(r, Outcome::Note(t("chat.memory.refused.duplicate")));
        // No match: a note with close lines.
        let r = run(&parse("/olvidar mi gato").unwrap(), &pet, false, "x");
        let Outcome::Note(n) = r else { panic!() };
        assert!(n.contains("mi perro se llama Toto"));
        let r = run(
            &parse("/olvidar something never saved").unwrap(),
            &pet,
            false,
            "x",
        );
        assert_eq!(r, Outcome::Note(t("chat.memory.no_match")));
        let r = run(
            &parse("/forget MI PERRO se llama toto").unwrap(),
            &pet,
            false,
            "x",
        );
        let Outcome::Changed(c) = r else { panic!() };
        assert_eq!(c.kind, MemoryChangeKind::Forgotten);
        assert!(pet.memory().memory().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn temporary_conversations_never_write() {
        let root = temp_root("cmd-temp");
        let pet = PetData::new(&root, "otto");
        let r = run(&parse("/recordar algo").unwrap(), &pet, true, "2026-12-17");
        assert_eq!(r, Outcome::Note(t("chat.memory.temporary")));
        assert!(!pet.memory_path().exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn empty_and_secret_get_notes() {
        let root = temp_root("cmd-notes");
        let pet = PetData::new(&root, "otto");
        let r = run(&parse("/recordar").unwrap(), &pet, false, "d");
        assert_eq!(r, Outcome::Note(t("chat.memory.usage")));
        let r = run(
            &parse("/recordar password: hunter2").unwrap(),
            &pet,
            false,
            "d",
        );
        assert_eq!(r, Outcome::Note(t("chat.memory.refused.secret")));
        assert!(!pet.memory_path().exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
