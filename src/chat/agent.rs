//! What a chat backend reports to the chat window, and what the window sends
//! back. Shared by the Claude backend and the offline stub.

use serde_json::Value;

/// Identifies an open card (the CLI's control request id).
pub type CardId = String;

#[derive(Debug, Clone, PartialEq)]
pub struct PermissionCard {
    pub id: CardId,
    pub tool_name: String,
    /// One line: the file, command, URL... the tool works on.
    pub summary: String,
    pub description: Option<String>,
    pub decision_reason: Option<String>,
    pub blocked_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub question: String,
    pub header: Option<String>,
    /// (label, description)
    pub options: Vec<(String, Option<String>)>,
    pub multi: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuestionCard {
    pub id: CardId,
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanCard {
    pub id: CardId,
    /// Markdown; empty when Claude did not write a plan file first.
    pub plan: String,
}

/// A command Claude Code offers in this session (built-in, custom or skill).
#[derive(Debug, Clone, PartialEq)]
pub struct CommandInfo {
    pub name: String,
    pub description: String,
    pub argument_hint: String,
}

/// A model the user can pick.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelInfo {
    /// What to send in `set_model` (an alias like `opus`, or `default`).
    pub value: String,
    pub display_name: String,
    pub description: String,
    /// The model id this choice resolves to, when Claude Code says.
    pub resolved: Option<String>,
}

/// The user's answer to a card.
#[derive(Debug, Clone, PartialEq)]
pub enum CardAnswer {
    AllowOnce,
    AllowForSession,
    Deny {
        feedback: Option<String>,
    },
    /// One entry per question, in order: the chosen labels plus any "Other" text.
    Answers(Vec<Vec<String>>),
    ApprovePlan,
    KeepPlanning {
        feedback: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// Claude Code cannot be used yet; the session has ended.
    Setup(crate::claude::setup::SetupProblem),
    /// The process is up; reported again at each turn.
    Ready {
        session_id: String,
        model: String,
        permission_mode: String,
    },
    /// Claude is thinking (its thoughts are not shown).
    Thinking,
    /// More reply text (Markdown).
    TextDelta(String),
    ToolStarted {
        id: String,
        name: String,
        summary: String,
    },
    ToolFinished {
        id: String,
        ok: bool,
        output: String,
    },
    Permission(PermissionCard),
    Question(QuestionCard),
    Plan(PlanCard),
    /// Claude withdrew the request, or the turn ended with the card open.
    CardCancelled(CardId),
    /// Commands available in the session (for the "/" list).
    Commands(Vec<CommandInfo>),
    /// Models the user can pick.
    Models(Vec<ModelInfo>),
    /// The permission mode changed (picker, plan approval).
    PermissionMode(String),
    /// The command the user sent only works in Claude Code's terminal UI.
    TerminalOnly,
    /// The pet's memory changed (its memory tool); shown as a notice with Undo.
    Memory(crate::pet_data::MemoryChange),
    /// Suggested answers (the stub's buttons); the label is sent as a message.
    Options(Vec<String>),
    TurnDone,
    TurnFailed(String),
    TurnStopped,
    /// The process ended. `error` is set when it was not asked to stop.
    Exited {
        error: Option<String>,
    },
}

/// One-line summary of a tool's input, for tool and permission cards.
pub fn tool_summary(name: &str, input: &Value, cwd: Option<&std::path::Path>) -> String {
    let get = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let path = |p: String| -> String {
        if let Some(cwd) = cwd {
            // Compare with one separator style: the folder may use '/' and Claude '\'.
            let base = cwd.to_string_lossy().replace('/', "\\");
            let base = base.trim_end_matches('\\');
            let norm = p.replace('/', "\\");
            if norm.len() > base.len()
                && norm.is_char_boundary(base.len())
                && norm[..base.len()].eq_ignore_ascii_case(base)
                && norm.as_bytes()[base.len()] == b'\\'
            {
                return p[base.len() + 1..].to_string();
            }
        }
        p
    };
    let first_line = |s: String| s.lines().next().unwrap_or("").to_string();
    let text = match name {
        "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => {
            let p = get("file_path");
            path(if p.is_empty() {
                get("notebook_path")
            } else {
                p
            })
        }
        "Bash" | "PowerShell" => first_line(get("command")),
        "Glob" => get("pattern"),
        "Grep" => {
            let p = get("path");
            if p.is_empty() {
                get("pattern")
            } else {
                format!("{} in {}", get("pattern"), path(p))
            }
        }
        "WebFetch" => get("url"),
        "WebSearch" => get("query"),
        "Task" | "Agent" => get("description"),
        n if n.starts_with(crate::claude::memory_tool::TOOL_PREFIX) => get("fact"),
        _ => String::new(),
    };
    truncate(&text, 120)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summaries() {
        let cwd = std::path::Path::new("C:\\work");
        assert_eq!(
            tool_summary(
                "Read",
                &json!({"file_path": "C:\\work\\src\\main.rs"}),
                Some(cwd)
            ),
            "src\\main.rs"
        );
        assert_eq!(
            tool_summary("Read", &json!({"file_path": "D:\\other.txt"}), Some(cwd)),
            "D:\\other.txt"
        );
        assert_eq!(
            tool_summary("Bash", &json!({"command": "ls\necho"}), None),
            "ls"
        );
        assert_eq!(tool_summary("Mystery", &json!({}), None), "");
    }
}
