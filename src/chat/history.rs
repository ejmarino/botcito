//! Saved chat sessions (`%APPDATA%\botcito\sessions.json`) and reading past
//! messages back from Claude Code's own transcript. The list keeps only
//! metadata; the conversation itself stays in Claude Code's transcript.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The chat continues the latest session if it was used this recently.
pub const CONTINUE_WITHIN: Duration = Duration::from_secs(8 * 60 * 60);
const TITLE_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSession {
    /// Claude Code's session id.
    pub id: String,
    pub title: String,
    pub folder: PathBuf,
    /// Unix seconds.
    pub created: u64,
    pub last_active: u64,
    /// Data id of the pet it was held with. Older entries have none; they
    /// open with the current pet. The prompt is always built from the
    /// current pet's files, so a resumed session gets the current texts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pet: Option<String>,
}

#[derive(Debug, Default)]
pub struct Store {
    path: PathBuf,
    sessions: Vec<SavedSession>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// First line of the first message, shortened.
pub fn title_from(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() <= TITLE_CHARS {
        return line.to_string();
    }
    let mut t: String = line.chars().take(TITLE_CHARS - 1).collect();
    t.push('…');
    t
}

impl Store {
    pub fn default_path() -> PathBuf {
        crate::config::Config::dir().join("sessions.json")
    }

    pub fn load(path: PathBuf) -> Self {
        let sessions = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { path, sessions }
    }

    fn save(&self) {
        let result = self
            .path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| {
                let json =
                    serde_json::to_string_pretty(&self.sessions).expect("sessions serialize");
                std::fs::write(&self.path, json)
            });
        if let Err(e) = result {
            eprintln!("botcito: failed to save sessions: {e}");
        }
    }

    /// Newest first.
    pub fn list(&self) -> Vec<SavedSession> {
        let mut v = self.sessions.clone();
        v.sort_by_key(|s| std::cmp::Reverse(s.last_active));
        v
    }

    pub fn get(&self, id: &str) -> Option<&SavedSession> {
        self.sessions.iter().find(|s| s.id == id)
    }

    /// A message was sent in `id` with pet `pet`: add it (titled by
    /// `first_text`) or bump it.
    pub fn touch(&mut self, id: &str, first_text: &str, folder: &Path, pet: &str, at: u64) {
        match self.sessions.iter_mut().find(|s| s.id == id) {
            Some(s) => {
                s.last_active = at;
                s.pet = Some(pet.to_string());
            }
            None => self.sessions.push(SavedSession {
                id: id.to_string(),
                title: title_from(first_text),
                folder: folder.to_path_buf(),
                created: at,
                last_active: at,
                pet: Some(pet.to_string()),
            }),
        }
        self.save();
    }

    pub fn rename(&mut self, id: &str, title: &str) {
        let title = title.trim();
        if title.is_empty() {
            return;
        }
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.title = title.to_string();
            self.save();
        }
    }

    pub fn remove(&mut self, id: &str) {
        let before = self.sessions.len();
        self.sessions.retain(|s| s.id != id);
        if self.sessions.len() != before {
            self.save();
        }
    }

    /// The session the chat opens with: the latest one, if used recently.
    pub fn default_session(&self, at: u64) -> Option<SavedSession> {
        self.list()
            .into_iter()
            .next()
            .filter(|s| at.saturating_sub(s.last_active) <= CONTINUE_WITHIN.as_secs())
    }
}

// ---- Transcripts ----

/// What a past message holds, read from a transcript.
#[derive(Debug, Clone, PartialEq)]
pub enum PastItem {
    Text(String),
    Tool {
        name: String,
        summary: String,
        ok: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PastMessage {
    pub user: bool,
    pub items: Vec<PastItem>,
}

/// Claude Code's transcript file for `id`: `<config>\projects\<any>\<id>.jsonl`.
/// Searched by name, so the folder-name encoding does not matter.
pub fn find_transcript(id: &str) -> Option<PathBuf> {
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude")))?;
    let file = format!("{id}.jsonl");
    std::fs::read_dir(config.join("projects"))
        .ok()?
        .flatten()
        .map(|d| d.path().join(&file))
        .find(|p| p.is_file())
}

/// Reads the visible conversation from a transcript: the user's own text,
/// Claude's text and its tool uses. Everything else (meta entries, sub-agent
/// lines, hook output, internal tools) is skipped. `None` if nothing could
/// be read.
pub fn read_transcript(text: &str, cwd: Option<&Path>) -> Option<Vec<PastMessage>> {
    let mut out: Vec<PastMessage> = Vec::new();
    let mut tool_index: Vec<(String, usize, usize)> = Vec::new(); // (tool id, msg, item)
    let mut parsed_any = false;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        parsed_any = true;
        let kind = v.get("type").and_then(Value::as_str);
        if !matches!(kind, Some("user" | "assistant"))
            || v.get("isMeta").and_then(Value::as_bool) == Some(true)
            || v.get("isSidechain").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let user = kind == Some("user");
        let content = v.get("message").and_then(|m| m.get("content"));
        let blocks: Vec<Value> = match content {
            Some(Value::String(s)) => vec![serde_json::json!({"type": "text", "text": s})],
            Some(Value::Array(a)) => a.clone(),
            _ => continue,
        };
        for b in blocks {
            match b.get("type").and_then(Value::as_str) {
                Some("text") => {
                    let t = b.get("text").and_then(Value::as_str).unwrap_or("").trim();
                    // Command echoes and other tagged internals start with '<'.
                    if t.is_empty() || (user && t.starts_with('<')) {
                        continue;
                    }
                    push(&mut out, user, PastItem::Text(t.to_string()));
                }
                Some("tool_use") if !user => {
                    let name = b
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let input = b.get("input").cloned().unwrap_or(Value::Null);
                    if matches!(name.as_str(), "AskUserQuestion" | "ExitPlanMode")
                        || is_plan_file(&name, &input)
                    {
                        continue;
                    }
                    let summary = super::agent::tool_summary(&name, &input, cwd);
                    push(
                        &mut out,
                        false,
                        PastItem::Tool {
                            name,
                            summary,
                            ok: true,
                        },
                    );
                    let id = b
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let m = out.len() - 1;
                    tool_index.push((id, m, out[m].items.len() - 1));
                }
                Some("tool_result") if user => {
                    let id = b.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
                    let failed = b.get("is_error").and_then(Value::as_bool) == Some(true);
                    if let Some((_, m, i)) = tool_index.iter().find(|(t, _, _)| t == id)
                        && let Some(PastItem::Tool { ok, .. }) = out[*m].items.get_mut(*i)
                    {
                        *ok = !failed;
                    }
                }
                _ => {}
            }
        }
    }
    parsed_any.then_some(out)
}

/// Adds to the last message if it has the same author, else starts one.
/// Tool results arrive as "user" lines, so they never split Claude's reply.
fn push(out: &mut Vec<PastMessage>, user: bool, item: PastItem) {
    match out.last_mut() {
        Some(m) if m.user == user => m.items.push(item),
        _ => out.push(PastMessage {
            user,
            items: vec![item],
        }),
    }
}

fn is_plan_file(name: &str, input: &Value) -> bool {
    name == "Write"
        && input
            .get("file_path")
            .and_then(Value::as_str)
            .map(|p| p.replace('/', "\\").to_ascii_lowercase())
            .is_some_and(|p| p.contains("\\plans\\") && p.ends_with(".md"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("botcito-test-{name}-{}", fastrand::u64(..)));
        Store::load(dir.join("sessions.json"))
    }

    #[test]
    fn touch_rename_remove_and_reload() {
        let mut s = temp_store("store");
        s.touch(
            "a",
            "First question\nmore",
            Path::new("C:\\work"),
            "otto",
            100,
        );
        s.touch("b", "Second", Path::new("C:\\other"), "gesia", 200);
        s.touch(
            "a",
            "ignored, already titled",
            Path::new("C:\\work"),
            "otto",
            300,
        );
        let list = s.list();
        assert_eq!(list[0].id, "a");
        assert_eq!(list[0].pet.as_deref(), Some("otto"));
        assert_eq!(list[1].pet.as_deref(), Some("gesia"));
        assert_eq!(list[0].title, "First question");
        assert_eq!(list[0].created, 100);
        assert_eq!(list[0].last_active, 300);
        s.rename("b", "  Renamed ");
        s.rename("b", "   ");
        let reloaded = Store::load(s.path.clone());
        assert_eq!(reloaded.get("b").unwrap().title, "Renamed");
        s.remove("a");
        let reloaded = Store::load(s.path.clone());
        assert!(reloaded.get("a").is_none());
        assert_eq!(reloaded.list().len(), 1);
        let _ = std::fs::remove_dir_all(s.path.parent().unwrap());
    }

    #[test]
    fn default_session_only_if_recent() {
        let mut s = temp_store("default");
        s.touch("old", "x", Path::new("C:\\w"), "otto", 1_000);
        s.touch("new", "y", Path::new("C:\\w"), "otto", 2_000);
        assert_eq!(s.default_session(2_000 + 60).unwrap().id, "new");
        let hours8 = CONTINUE_WITHIN.as_secs();
        assert_eq!(s.default_session(2_000 + hours8).unwrap().id, "new");
        assert!(s.default_session(2_000 + hours8 + 1).is_none());
        assert!(temp_store("empty").default_session(5).is_none());
        let _ = std::fs::remove_dir_all(s.path.parent().unwrap());
    }

    #[test]
    fn old_sessions_without_pet_still_load() {
        let s = temp_store("old");
        std::fs::create_dir_all(s.path.parent().unwrap()).unwrap();
        let old = r#"[{"id":"x","title":"T","folder":"C:\\w","created":1,"last_active":2}]"#;
        std::fs::write(&s.path, old).unwrap();
        let mut s = Store::load(s.path.clone());
        assert_eq!(s.get("x").unwrap().pet, None);
        assert_eq!(s.list().len(), 1);
        // The next message records the current pet.
        s.touch("x", "y", Path::new("C:\\w"), "gesia", 3);
        let s = Store::load(s.path.clone());
        assert_eq!(s.get("x").unwrap().pet.as_deref(), Some("gesia"));
        let _ = std::fs::remove_dir_all(s.path.parent().unwrap());
    }

    #[test]
    fn titles_are_shortened() {
        assert_eq!(title_from("  hi\nthere"), "hi");
        let long = "x".repeat(100);
        assert_eq!(title_from(&long).chars().count(), TITLE_CHARS);
    }

    const SAMPLE: &str = r#"{"type":"queue-operation","operation":"enqueue"}
{"type":"user","message":{"role":"user","content":[{"type":"text","text":"What is in main.rs?"}]},"isSidechain":false}
{"type":"ai-title","aiTitle":"main.rs"}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":""}]}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"C:\\w\\main.rs"}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"fn main"}]}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"false"}}]}}
{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"exit 1"}]}}
{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"It prints hello."}]}}
{"type":"user","message":{"role":"user","content":"<command-name>/context</command-name>"}}
{"type":"user","isMeta":true,"message":{"role":"user","content":"Caveat: internal"}}
{"type":"user","message":{"role":"user","content":"Thanks!"}}
{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"sub-agent"}]}}"#;

    #[test]
    fn reads_the_visible_conversation() {
        let msgs = read_transcript(SAMPLE, Some(Path::new("C:\\w"))).unwrap();
        assert_eq!(msgs.len(), 3);
        assert!(msgs[0].user);
        assert_eq!(
            msgs[0].items,
            vec![PastItem::Text("What is in main.rs?".into())]
        );
        assert!(!msgs[1].user);
        assert_eq!(
            msgs[1].items,
            vec![
                PastItem::Tool {
                    name: "Read".into(),
                    summary: "main.rs".into(),
                    ok: true
                },
                PastItem::Tool {
                    name: "Bash".into(),
                    summary: "false".into(),
                    ok: false
                },
                PastItem::Text("It prints hello.".into()),
            ]
        );
        assert_eq!(msgs[2].items, vec![PastItem::Text("Thanks!".into())]);
    }

    #[test]
    fn corrupt_transcript_reads_as_nothing() {
        assert_eq!(read_transcript("not json\n{broken", None), None);
        assert_eq!(read_transcript("", None), None);
    }
}
