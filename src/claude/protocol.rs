//! Claude Code's stream-json protocol: one JSON object per line on stdin and
//! stdout. Parsing goes through `serde_json::Value`, so key order does not
//! matter and anything new or unknown becomes `Other` instead of an error.
//! Shapes were checked against the recordings in `fixtures/`.

use crate::chat::agent::{CommandInfo, ModelInfo};
use serde_json::{Value, json};

/// A content block of an assistant or user message.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Text(String),
    Thinking,
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
    Other,
}

/// The parts of the Messages API stream that Botcito uses.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    MessageStart,
    TextStart { index: u64 },
    ThinkingStart { index: u64 },
    ToolUseStart { index: u64 },
    TextDelta { index: u64, text: String },
    BlockStop { index: u64 },
    MessageStop,
    Other,
}

/// A request the CLI makes to its host (us).
#[derive(Debug, Clone, PartialEq)]
pub enum ControlRequest {
    CanUseTool(Box<ToolRequest>),
    /// A JSON-RPC message for an in-process ("sdk") MCP server.
    McpMessage {
        server_name: String,
        message: Value,
    },
    Other {
        subtype: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolRequest {
    pub tool_name: String,
    pub display_name: Option<String>,
    pub input: Value,
    pub description: Option<String>,
    pub decision_reason: Option<String>,
    pub blocked_path: Option<String>,
    pub suggestions: Vec<Value>,
    pub tool_use_id: Option<String>,
    pub requires_user_interaction: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Init {
    pub session_id: String,
    pub model: String,
    pub permission_mode: String,
    pub version: Option<String>,
    pub api_key_source: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnResult {
    pub is_error: bool,
    pub subtype: String,
    pub result: Option<String>,
    pub terminal_reason: Option<String>,
    pub errors: Vec<String>,
    pub session_id: Option<String>,
    /// HTTP status of a failed API call (401 for a bad key).
    pub api_error_status: Option<u64>,
}

/// One line the CLI wrote on stdout.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Init(Init),
    Stream {
        /// Set when the event belongs to a sub-agent's conversation.
        parent_tool_use_id: Option<String>,
        message_id: Option<String>,
        event: StreamEvent,
    },
    Assistant {
        parent_tool_use_id: Option<String>,
        message_id: Option<String>,
        /// `"<synthetic>"` for the output of local slash commands.
        model: Option<String>,
        blocks: Vec<Block>,
    },
    User {
        parent_tool_use_id: Option<String>,
        blocks: Vec<Block>,
    },
    Result(TurnResult),
    ControlRequest {
        request_id: String,
        request: ControlRequest,
    },
    ControlResponse {
        request_id: String,
        error: Option<String>,
        /// The answer's payload (for `initialize`: commands, models...).
        response: Value,
    },
    /// `system/commands_changed`: the command list was replaced.
    CommandsChanged(Vec<CommandInfo>),
    ControlCancel {
        request_id: String,
    },
    Other,
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn parent(v: &Value) -> Option<String> {
    s(v, "parent_tool_use_id")
}

fn blocks(message: &Value) -> Vec<Block> {
    let Some(content) = message.get("content") else {
        return Vec::new();
    };
    if let Some(text) = content.as_str() {
        return vec![Block::Text(text.to_owned())];
    }
    content
        .as_array()
        .map(|a| a.iter().map(block).collect())
        .unwrap_or_default()
}

fn block(b: &Value) -> Block {
    match b.get("type").and_then(Value::as_str) {
        Some("text") => Block::Text(s(b, "text").unwrap_or_default()),
        Some("thinking") | Some("redacted_thinking") => Block::Thinking,
        Some("tool_use") => Block::ToolUse {
            id: s(b, "id").unwrap_or_default(),
            name: s(b, "name").unwrap_or_default(),
            input: b.get("input").cloned().unwrap_or(Value::Null),
        },
        Some("tool_result") => Block::ToolResult {
            tool_use_id: s(b, "tool_use_id").unwrap_or_default(),
            content: tool_result_text(b.get("content")),
            is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
        },
        _ => Block::Other,
    }
}

/// A tool result's content is a string or a list of blocks; keep the text.
fn tool_result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(t)) => t.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn stream_event(e: &Value) -> StreamEvent {
    let index = e.get("index").and_then(Value::as_u64).unwrap_or(0);
    match e.get("type").and_then(Value::as_str) {
        Some("message_start") => StreamEvent::MessageStart,
        Some("message_stop") => StreamEvent::MessageStop,
        Some("content_block_stop") => StreamEvent::BlockStop { index },
        Some("content_block_start") => {
            match e
                .get("content_block")
                .and_then(|b| b.get("type"))
                .and_then(Value::as_str)
            {
                Some("text") => StreamEvent::TextStart { index },
                Some("thinking") | Some("redacted_thinking") => {
                    StreamEvent::ThinkingStart { index }
                }
                Some("tool_use") | Some("server_tool_use") => StreamEvent::ToolUseStart { index },
                _ => StreamEvent::Other,
            }
        }
        Some("content_block_delta") => {
            let d = e.get("delta").unwrap_or(&Value::Null);
            match d.get("type").and_then(Value::as_str) {
                Some("text_delta") => StreamEvent::TextDelta {
                    index,
                    text: s(d, "text").unwrap_or_default(),
                },
                _ => StreamEvent::Other,
            }
        }
        _ => StreamEvent::Other,
    }
}

fn control_request(r: &Value) -> ControlRequest {
    let subtype = s(r, "subtype").unwrap_or_default();
    if subtype == "mcp_message"
        && let (Some(server_name), Some(message)) = (s(r, "server_name"), r.get("message"))
    {
        return ControlRequest::McpMessage {
            server_name,
            message: message.clone(),
        };
    }
    if subtype != "can_use_tool" {
        return ControlRequest::Other { subtype };
    }
    ControlRequest::CanUseTool(Box::new(ToolRequest {
        tool_name: s(r, "tool_name").unwrap_or_default(),
        display_name: s(r, "display_name"),
        input: r.get("input").cloned().unwrap_or(Value::Null),
        description: s(r, "description"),
        decision_reason: s(r, "decision_reason"),
        blocked_path: s(r, "blocked_path"),
        suggestions: r
            .get("permission_suggestions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        tool_use_id: s(r, "tool_use_id"),
        requires_user_interaction: r
            .get("requires_user_interaction")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }))
}

/// Parses one stdout line. Lines that are not JSON objects give `None`.
pub fn parse_line(line: &str) -> Option<Incoming> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if !v.is_object() {
        return None;
    }
    let msg = match v.get("type").and_then(Value::as_str) {
        Some("system") if v.get("subtype").and_then(Value::as_str) == Some("init") => {
            Incoming::Init(Init {
                session_id: s(&v, "session_id").unwrap_or_default(),
                model: s(&v, "model").unwrap_or_default(),
                permission_mode: s(&v, "permissionMode").unwrap_or_default(),
                version: s(&v, "claude_code_version"),
                api_key_source: s(&v, "apiKeySource"),
            })
        }
        Some("system") if v.get("subtype").and_then(Value::as_str) == Some("commands_changed") => {
            Incoming::CommandsChanged(parse_commands(v.get("commands").unwrap_or(&Value::Null)))
        }
        Some("stream_event") => Incoming::Stream {
            parent_tool_use_id: parent(&v),
            message_id: s(&v, "api_message_id"),
            event: stream_event(v.get("event").unwrap_or(&Value::Null)),
        },
        Some("assistant") => Incoming::Assistant {
            parent_tool_use_id: parent(&v),
            message_id: v.get("message").and_then(|m| s(m, "id")),
            model: v.get("message").and_then(|m| s(m, "model")),
            blocks: blocks(v.get("message").unwrap_or(&Value::Null)),
        },
        Some("user") => Incoming::User {
            parent_tool_use_id: parent(&v),
            blocks: blocks(v.get("message").unwrap_or(&Value::Null)),
        },
        Some("result") => Incoming::Result(TurnResult {
            is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false),
            subtype: s(&v, "subtype").unwrap_or_default(),
            result: s(&v, "result"),
            terminal_reason: s(&v, "terminal_reason"),
            errors: v
                .get("errors")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            session_id: s(&v, "session_id"),
            api_error_status: v.get("api_error_status").and_then(Value::as_u64),
        }),
        Some("control_request") => Incoming::ControlRequest {
            request_id: s(&v, "request_id").unwrap_or_default(),
            request: control_request(v.get("request").unwrap_or(&Value::Null)),
        },
        Some("control_response") => {
            let r = v.get("response").unwrap_or(&Value::Null);
            Incoming::ControlResponse {
                request_id: s(r, "request_id").unwrap_or_default(),
                error: if s(r, "subtype").as_deref() == Some("error") {
                    Some(s(r, "error").unwrap_or_default())
                } else {
                    None
                },
                response: r.get("response").cloned().unwrap_or(Value::Null),
            }
        }
        Some("control_cancel_request") => Incoming::ControlCancel {
            request_id: s(&v, "request_id").unwrap_or_default(),
        },
        _ => Incoming::Other,
    };
    Some(msg)
}

/// `[{name, description, argumentHint}]` from `initialize` or `commands_changed`.
pub fn parse_commands(v: &Value) -> Vec<CommandInfo> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    Some(CommandInfo {
                        name: s(c, "name")?,
                        description: s(c, "description").unwrap_or_default(),
                        argument_hint: s(c, "argumentHint").unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `[{value, displayName, description, resolvedModel}]` from `initialize`.
pub fn parse_models(v: &Value) -> Vec<ModelInfo> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    let value = s(m, "value")?;
                    Some(ModelInfo {
                        display_name: s(m, "displayName").unwrap_or_else(|| value.clone()),
                        description: s(m, "description").unwrap_or_default(),
                        resolved: s(m, "resolvedModel"),
                        value,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---- Lines we write ----

pub fn user_message(text: &str) -> String {
    json!({
        "type": "user",
        "message": {"role": "user", "content": [{"type": "text", "text": text}]}
    })
    .to_string()
}

/// Our own control request (interrupt, set_model, set_permission_mode...).
pub fn control_request_line(request_id: &str, subtype: &str, mut extra: Value) -> String {
    if let Some(obj) = extra.as_object_mut() {
        obj.insert("subtype".into(), Value::String(subtype.into()));
    } else {
        extra = json!({"subtype": subtype});
    }
    json!({"type": "control_request", "request_id": request_id, "request": extra}).to_string()
}

/// A successful answer to a `can_use_tool` request.
pub fn permission_response(
    request_id: &str,
    mut decision: Value,
    tool_use_id: Option<&str>,
) -> String {
    if let (Some(obj), Some(id)) = (decision.as_object_mut(), tool_use_id) {
        obj.insert("toolUseID".into(), Value::String(id.into()));
    }
    json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": request_id, "response": decision}
    })
    .to_string()
}

pub fn allow(input: &Value) -> Value {
    json!({"behavior": "allow", "updatedInput": input})
}

pub fn allow_with_permissions(input: &Value, permissions: Vec<Value>) -> Value {
    json!({"behavior": "allow", "updatedInput": input, "updatedPermissions": permissions})
}

pub fn deny(message: &str) -> Value {
    json!({"behavior": "deny", "message": message})
}

/// An error answer, for control requests Botcito does not handle.
/// A successful answer to an `mcp_message` request.
pub fn mcp_response(request_id: &str, message: Value) -> String {
    json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": request_id, "response": {"mcp_response": message}}
    })
    .to_string()
}

pub fn error_response(request_id: &str, error: &str) -> String {
    json!({
        "type": "control_response",
        "response": {"subtype": "error", "request_id": request_id, "error": error}
    })
    .to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every recorded fixture: (name, contents).
    pub(crate) fn fixtures() -> Vec<(&'static str, &'static str)> {
        vec![
            ("apikey-fake", include_str!("fixtures/apikey-fake.ndjson")),
            ("ask-multi", include_str!("fixtures/ask-multi.ndjson")),
            ("ask-single", include_str!("fixtures/ask-single.ndjson")),
            ("bash-deny", include_str!("fixtures/bash-deny.ndjson")),
            ("bash-session", include_str!("fixtures/bash-session.ndjson")),
            ("error", include_str!("fixtures/error.ndjson")),
            (
                "slash-context",
                include_str!("fixtures/slash-context.ndjson"),
            ),
            ("slash-help", include_str!("fixtures/slash-help.ndjson")),
            ("interrupt", include_str!("fixtures/interrupt.ndjson")),
            ("nopersist", include_str!("fixtures/nopersist.ndjson")),
            ("perm-allow", include_str!("fixtures/perm-allow.ndjson")),
            ("mcp-remember", include_str!("fixtures/mcp-remember.ndjson")),
            ("plan-approve", include_str!("fixtures/plan-approve.ndjson")),
            ("plan-reject", include_str!("fixtures/plan-reject.ndjson")),
            ("read", include_str!("fixtures/read.ndjson")),
            ("resume", include_str!("fixtures/resume.ndjson")),
        ]
    }

    /// The lines Claude wrote, without the `<< ` prefix.
    pub(crate) fn claude_lines(fixture: &str) -> impl Iterator<Item = &str> {
        fixture.lines().filter_map(|l| l.strip_prefix("<< "))
    }

    #[test]
    fn every_fixture_line_parses() {
        for (name, text) in fixtures() {
            let mut results = 0;
            for line in claude_lines(text) {
                let parsed = parse_line(line);
                assert!(parsed.is_some(), "{name}: unparsed line {line}");
                if matches!(parsed, Some(Incoming::Result(_))) {
                    results += 1;
                }
            }
            assert_eq!(results, 1, "{name}: expected one result line");
        }
    }

    #[test]
    fn initialize_response_has_commands_and_models() {
        let line = claude_lines(include_str!("fixtures/initialize.ndjson"))
            .next()
            .unwrap();
        let Some(Incoming::ControlResponse {
            response,
            request_id,
            ..
        }) = parse_line(line)
        else {
            panic!("not a control response");
        };
        assert_eq!(request_id, "botcito-init-1");
        let cmds = parse_commands(&response["commands"]);
        assert!(
            cmds.iter()
                .any(|c| c.name == "context" && !c.description.is_empty())
        );
        let models = parse_models(&response["models"]);
        assert!(models.iter().any(|m| m.value == "default"));
        // Botcito never keeps account details; the fixture has none either.
        assert!(response.get("account").is_none());
    }

    #[test]
    fn unknown_type_is_other() {
        assert_eq!(
            parse_line(r#"{"type":"brand_new_thing","x":1}"#),
            Some(Incoming::Other)
        );
        assert_eq!(
            parse_line(r#"{"type":"system","subtype":"hook_started"}"#),
            Some(Incoming::Other)
        );
        assert_eq!(parse_line("not json"), None);
        assert_eq!(parse_line("[1,2]"), None);
    }

    #[test]
    fn init_fields() {
        let line = claude_lines(include_str!("fixtures/apikey-fake.ndjson"))
            .find(|l| l.contains(r#""subtype":"init""#))
            .unwrap();
        let Some(Incoming::Init(init)) = parse_line(line) else {
            panic!("not init");
        };
        assert_eq!(init.api_key_source.as_deref(), Some("ANTHROPIC_API_KEY"));
        assert_eq!(init.version.as_deref(), Some("2.1.337"));
        assert_eq!(init.permission_mode, "default");
    }

    #[test]
    fn can_use_tool_fields() {
        let line = claude_lines(include_str!("fixtures/ask-single.ndjson"))
            .find(|l| l.contains("control_request"))
            .unwrap();
        let Some(Incoming::ControlRequest {
            request: ControlRequest::CanUseTool(req),
            request_id,
        }) = parse_line(line)
        else {
            panic!("not can_use_tool");
        };
        assert!(!request_id.is_empty());
        assert_eq!(req.tool_name, "AskUserQuestion");
        assert!(req.requires_user_interaction);
        assert!(req.tool_use_id.is_some());
    }

    #[test]
    fn response_shapes() {
        let line = permission_response("r1", deny("no"), Some("t1"));
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["type"], "control_response");
        assert_eq!(v["response"]["request_id"], "r1");
        assert_eq!(v["response"]["response"]["behavior"], "deny");
        assert_eq!(v["response"]["response"]["toolUseID"], "t1");
        let line = control_request_line("i1", "interrupt", Value::Null);
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["request"]["subtype"], "interrupt");
    }
}
