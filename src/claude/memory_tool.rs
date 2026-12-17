//! Botcito's in-process MCP server, `botcito`, with the pet's two memory
//! tools: `remember` and `forget`. Claude Code sends its JSON-RPC messages as
//! `mcp_message` control requests (see the spike notes in
//! `openspec/changes/pet-personality-memory/design.md`); every write goes
//! through [`crate::pet_data`], so Botcito validates it and knows the exact change.

use crate::pet_data::{ChangeError, Forgot, MemoryChange, MemoryChangeKind, PetData, Refusal};
use serde_json::{Value, json};

/// Name of the server in `--mcp-config` and in `mcp_message` requests.
pub const SERVER: &str = "botcito";
pub const REMEMBER: &str = "remember";
pub const FORGET: &str = "forget";
/// How the tools are named in the stream (`mcp__<server>__<tool>`).
pub const TOOL_PREFIX: &str = "mcp__botcito__";

/// The `--mcp-config` content that declares the server.
pub fn mcp_config() -> String {
    json!({"mcpServers": {SERVER: {"type": "sdk", "name": SERVER, "alwaysLoad": true}}}).to_string()
}

/// `--allowedTools` entries: both tools run without a permission card.
pub fn allowed_tools() -> [String; 2] {
    [
        format!("{TOOL_PREFIX}{REMEMBER}"),
        format!("{TOOL_PREFIX}{FORGET}"),
    ]
}

/// The memory tools of one pet's conversation.
#[derive(Debug, Clone)]
pub struct MemoryServer {
    pub pet: PetData,
    /// Today's date as `YYYY-MM-DD` (replaced in tests).
    pub today: fn() -> String,
}

impl MemoryServer {
    pub fn new(pet: PetData) -> Self {
        Self {
            pet,
            today: crate::pet_data::today,
        }
    }

    /// Answers one JSON-RPC message. Returns the `mcp_response` to send back
    /// and the memory change it made, if any.
    pub fn handle(&self, message: &Value) -> (Value, Option<MemoryChange>) {
        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Value::as_str).unwrap_or("");
        let Some(id) = id else {
            // A notification (`notifications/initialized`): nothing to answer,
            // but the control request still needs a reply.
            return (json!({"jsonrpc": "2.0", "result": {}, "id": 0}), None);
        };
        let (result, change) = match method {
            "initialize" => {
                let version = message
                    .pointer("/params/protocolVersion")
                    .cloned()
                    .unwrap_or_else(|| json!("2025-06-18"));
                (
                    json!({
                        "protocolVersion": version,
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": SERVER, "version": env!("CARGO_PKG_VERSION")}
                    }),
                    None,
                )
            }
            "tools/list" => (json!({"tools": tools()}), None),
            "tools/call" => {
                let name = message.pointer("/params/name").and_then(Value::as_str);
                let fact = message
                    .pointer("/params/arguments/fact")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                match name {
                    Some(REMEMBER) => self.remember(fact),
                    Some(FORGET) => self.forget(fact),
                    _ => {
                        return (
                            rpc_error(id, -32602, &format!("Unknown tool {name:?}")),
                            None,
                        );
                    }
                }
            }
            "ping" => (json!({}), None),
            _ => return (rpc_error(id, -32601, "Method not found"), None),
        };
        (
            json!({"jsonrpc": "2.0", "id": id, "result": result}),
            change,
        )
    }

    fn remember(&self, fact: &str) -> (Value, Option<MemoryChange>) {
        let today = (self.today)();
        let r = self.pet.change_memory(|m| {
            let r = m.remember(fact, &today);
            let changed = r.is_ok();
            (r, changed)
        });
        match r {
            Ok(Ok(line)) => (
                text_result(&format!("Saved to memory: {}", line.display()), false),
                Some(MemoryChange {
                    pet: self.pet.id.clone(),
                    kind: MemoryChangeKind::Saved,
                    line,
                    position: 0,
                }),
            ),
            Ok(Err(refusal)) => (text_result(refusal_text(&refusal), true), None),
            Err(e) => (text_result(&change_error_text(&e), true), None),
        }
    }

    fn forget(&self, fact: &str) -> (Value, Option<MemoryChange>) {
        let r = self.pet.change_memory(|m| {
            let f = m.forget(fact);
            let changed = matches!(f, Forgot::Removed { .. });
            (f, changed)
        });
        match r {
            Ok(Forgot::Removed { line, position }) => (
                text_result(&format!("Removed from memory: {}", line.display()), false),
                Some(MemoryChange {
                    pet: self.pet.id.clone(),
                    kind: MemoryChangeKind::Forgotten,
                    line,
                    position,
                }),
            ),
            Ok(Forgot::NoMatch { close }) => {
                let mut t = "No memory line matches that text; nothing was removed.".to_string();
                if !close.is_empty() {
                    t.push_str(" Close lines:");
                    for l in close {
                        t.push_str("\n- ");
                        t.push_str(&l.display());
                    }
                }
                (text_result(&t, true), None)
            }
            Err(e) => (text_result(&change_error_text(&e), true), None),
        }
    }
}

fn tools() -> Value {
    let schema = |what: &str| {
        json!({
            "type": "object",
            "properties": {"fact": {"type": "string", "description": what}},
            "required": ["fact"],
            "additionalProperties": false
        })
    };
    // `alwaysLoad` keeps the tools out of tool search (no extra ToolSearch step).
    json!([
        {
            "name": REMEMBER,
            "description": "Save one short, lasting fact to your memory, following your memory rules. One line, at most 300 characters; Botcito adds the date. The user sees the save and can undo it.",
            "inputSchema": schema("The fact, one line, written so it makes sense on its own later."),
            "_meta": {"anthropic/alwaysLoad": true}
        },
        {
            "name": FORGET,
            "description": "Remove one fact from your memory, for example when the user says it is wrong or outdated. Give the fact's text as it appears in your memory (the date is not needed).",
            "inputSchema": schema("The text of the memory line to remove."),
            "_meta": {"anthropic/alwaysLoad": true}
        }
    ])
}

fn text_result(text: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn refusal_text(r: &Refusal) -> &'static str {
    match r {
        Refusal::Empty => "Not saved: the fact is empty.",
        Refusal::TooLong => {
            "Not saved: a memory line can have at most 300 characters. Write it shorter."
        }
        Refusal::MultiLine => {
            "Not saved: a memory line must be a single line. Save one fact per call."
        }
        Refusal::Secret => {
            "Not saved: it looks like a password, key or token, and secrets are never saved to memory."
        }
        Refusal::Duplicate => "Not saved: this fact is already in your memory.",
    }
}

fn change_error_text(e: &ChangeError) -> String {
    match e {
        ChangeError::Unreadable => "Memory cannot be changed now: the memory file cannot be read. The user can fix it in Botcito's Options.".into(),
        ChangeError::Io(e) => format!("Memory could not be written: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet_data::tests::temp_root;

    fn server(name: &str) -> (MemoryServer, std::path::PathBuf) {
        let root = temp_root(name);
        let s = MemoryServer {
            pet: PetData::new(&root, "otto"),
            today: || "2026-12-17".into(),
        };
        (s, root)
    }

    fn call(s: &MemoryServer, tool: &str, fact: &str) -> (Value, Option<MemoryChange>) {
        s.handle(&json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": {"name": tool, "arguments": {"fact": fact}}}))
    }

    #[test]
    fn config_and_allowed_tools() {
        let v: Value = serde_json::from_str(&mcp_config()).unwrap();
        assert_eq!(v["mcpServers"]["botcito"]["type"], "sdk");
        assert_eq!(
            allowed_tools(),
            ["mcp__botcito__remember", "mcp__botcito__forget"]
        );
    }

    #[test]
    fn lists_both_tools_with_schemas() {
        let (s, _) = server("list");
        let (r, _) = s.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}));
        let tools = r["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["remember", "forget"]);
        assert!(
            tools
                .iter()
                .all(|t| t["inputSchema"]["required"][0] == "fact")
        );
    }

    #[test]
    fn remember_then_forget() {
        let (s, root) = server("call");
        let (r, change) = call(&s, "remember", "  Likes tea ");
        assert_eq!(r["id"], 5);
        assert_eq!(r["result"]["isError"], false);
        let change = change.unwrap();
        assert_eq!(change.kind, MemoryChangeKind::Saved);
        assert_eq!(change.line.display(), "2026-12-17 Likes tea");
        let (r, change) = call(&s, "remember", "likes TEA");
        assert_eq!(r["result"]["isError"], true);
        assert!(change.is_none());
        let (r, change) = call(&s, "forget", "Likes coffee");
        assert!(change.is_none());
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("nothing was removed"));
        let (_, change) = call(&s, "forget", "likes tea");
        assert_eq!(change.unwrap().kind, MemoryChangeKind::Forgotten);
        assert!(s.pet.memory().memory().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn secrets_are_refused_and_nothing_is_written() {
        let (s, root) = server("secret");
        let (r, change) = call(&s, "remember", "password: hunter2");
        assert!(change.is_none());
        assert!(
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("secrets")
        );
        assert!(!s.pet.memory_path().exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn unknown_methods_and_tools_get_errors() {
        let (s, _) = server("unknown");
        let (r, _) = s.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "resources/list"}));
        assert_eq!(r["error"]["code"], -32601);
        let (r, _) = call(&s, "edit_personality", "x");
        assert_eq!(r["error"]["code"], -32602);
        let (r, _) = s.handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        assert!(r.get("error").is_none());
    }
}
