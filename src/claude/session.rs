//! State machine of one Claude Code process: turns protocol lines into
//! [`AgentEvent`]s for the chat window and builds the lines we send back.
//! Pure (no I/O), so it can be tested by replaying the recorded fixtures.

use super::memory_tool::{self, MemoryServer};
use super::protocol::{self, Block, ControlRequest, Incoming, StreamEvent, ToolRequest};
use crate::chat::agent::{
    AgentEvent, CardAnswer, CardId, PermissionCard, PlanCard, Question, QuestionCard, tool_summary,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// What a fed line produced.
#[derive(Debug, Default, PartialEq)]
pub struct Output {
    pub events: Vec<AgentEvent>,
    /// Lines to write to the CLI's stdin (answers to its control requests).
    pub replies: Vec<String>,
}

#[derive(Debug)]
enum Pending {
    Permission {
        req: ToolRequest,
    },
    Question {
        req: ToolRequest,
        questions: Vec<Question>,
    },
    Plan {
        req: ToolRequest,
    },
}

#[derive(Debug, Default)]
pub struct SessionState {
    cwd: Option<PathBuf>,
    pending: HashMap<CardId, Pending>,
    /// Pending ids in arrival order, to cancel them in order.
    pending_order: Vec<CardId>,
    open_tools: HashSet<String>,
    /// Content of the latest plan file Claude wrote (plan mode).
    last_plan: Option<String>,
    text_in_turn: bool,
    tool_since_text: bool,
    /// API message ids that streamed text deltas (their full text is not repeated).
    streamed_ids: HashSet<String>,
    interrupting: bool,
    next_request: u64,
    /// Our `initialize` request, whose answer carries commands and models.
    init_request: Option<String>,
    /// Claude Code's plan folder; writes of plan files there need no card.
    plans_dir: Option<PathBuf>,
    /// Current permission mode, and the last one that was not `plan`.
    mode: String,
    build_mode: String,
    /// The pet's memory tools; `None` in temporary conversations (the CLI is
    /// not told about the server then, and any message for it is refused).
    memory: Option<MemoryServer>,
}

impl SessionState {
    pub fn new(cwd: Option<PathBuf>, plans_dir: Option<PathBuf>) -> Self {
        Self {
            cwd,
            plans_dir,
            mode: "default".into(),
            build_mode: "default".into(),
            ..Default::default()
        }
    }

    /// Serves the `botcito` MCP server (memory tools) for this pet.
    pub fn with_memory(mut self, server: MemoryServer) -> Self {
        self.memory = Some(server);
        self
    }

    /// The `initialize` request, sent right after start.
    pub fn initialize(&mut self) -> String {
        let id = self.request_id("init");
        self.init_request = Some(id.clone());
        protocol::control_request_line(&id, "initialize", Value::Null)
    }

    fn note_mode(&mut self, mode: &str) {
        self.mode = mode.to_string();
        if mode != "plan" && !mode.is_empty() {
            self.build_mode = mode.to_string();
        }
    }

    /// The line that sends a user message; starts a turn.
    pub fn user_message(&mut self, text: &str) -> String {
        self.text_in_turn = false;
        self.tool_since_text = false;
        self.interrupting = false;
        protocol::user_message(text)
    }

    /// The line that interrupts the current turn.
    pub fn interrupt(&mut self) -> String {
        self.interrupting = true;
        let id = self.request_id("interrupt");
        protocol::control_request_line(&id, "interrupt", Value::Null)
    }

    pub fn set_model(&mut self, model: &str) -> String {
        let id = self.request_id("model");
        protocol::control_request_line(&id, "set_model", json!({ "model": model }))
    }

    pub fn set_permission_mode(&mut self, mode: &str) -> String {
        self.note_mode(mode);
        let id = self.request_id("mode");
        protocol::control_request_line(&id, "set_permission_mode", json!({ "mode": mode }))
    }

    fn request_id(&mut self, what: &str) -> String {
        self.next_request += 1;
        format!("botcito-{what}-{}", self.next_request)
    }

    #[cfg(test)]
    pub fn has_open_cards(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The lines for the user's answer to an open card; empty when the card
    /// is no longer open. Approving a plan also leaves plan mode.
    pub fn answer(&mut self, id: &str, answer: CardAnswer) -> Vec<String> {
        let Some(pending) = self.pending.remove(id) else {
            return Vec::new();
        };
        let mut after = Vec::new();
        self.pending_order.retain(|p| p != id);
        let (req, decision) = match pending {
            Pending::Permission { req } => {
                let d = match answer {
                    CardAnswer::AllowOnce => protocol::allow(&req.input),
                    CardAnswer::AllowForSession => protocol::allow_with_permissions(
                        &req.input,
                        req.suggestions.iter().map(session_scoped).collect(),
                    ),
                    CardAnswer::Deny { feedback } => {
                        protocol::deny(&denial("denied this action", feedback))
                    }
                    _ => protocol::deny("User denied this action."),
                };
                (req, d)
            }
            Pending::Question { req, questions } => {
                let d = match answer {
                    CardAnswer::Answers(picks) => {
                        let mut answers = serde_json::Map::new();
                        for (q, pick) in questions.iter().zip(picks) {
                            if !pick.is_empty() {
                                answers.insert(q.question.clone(), Value::String(pick.join(", ")));
                            }
                        }
                        let mut input = req.input.clone();
                        if let Some(obj) = input.as_object_mut() {
                            obj.insert("answers".into(), Value::Object(answers));
                        }
                        protocol::allow(&input)
                    }
                    _ => protocol::deny("The user declined to answer."),
                };
                (req, d)
            }
            Pending::Plan { req } => {
                let d = match answer {
                    CardAnswer::ApprovePlan => {
                        if self.mode == "plan" {
                            let back = self.build_mode.clone();
                            after.push(self.set_permission_mode(&back));
                        }
                        protocol::allow(&req.input)
                    }
                    CardAnswer::KeepPlanning { feedback } => protocol::deny(&match feedback {
                        Some(f) if !f.trim().is_empty() => {
                            format!("The user asked you to keep planning and said:\n{}", f.trim())
                        }
                        _ => "The user asked you to keep planning. Revise the plan and call ExitPlanMode again."
                            .to_string(),
                    }),
                    _ => protocol::deny("The user asked you to keep planning."),
                };
                (req, d)
            }
        };
        let mut lines = vec![protocol::permission_response(
            id,
            decision,
            req.tool_use_id.as_deref(),
        )];
        lines.extend(after);
        lines
    }

    /// Current permission mode as last reported or set.
    #[cfg(test)]
    pub fn mode(&self) -> &str {
        &self.mode
    }

    /// Feeds one parsed stdout line.
    pub fn feed(&mut self, msg: Incoming) -> Output {
        let mut out = Output::default();
        match msg {
            Incoming::Init(init) => {
                self.note_mode(&init.permission_mode);
                out.events.push(AgentEvent::Ready {
                    session_id: init.session_id,
                    model: init.model,
                    permission_mode: init.permission_mode,
                })
            }
            Incoming::Stream {
                parent_tool_use_id: None,
                message_id,
                event,
            } => match event {
                StreamEvent::ThinkingStart { .. } => out.events.push(AgentEvent::Thinking),
                StreamEvent::TextStart { .. } => self.start_text(&mut out),
                StreamEvent::TextDelta { text, .. } => {
                    if let Some(id) = message_id {
                        self.streamed_ids.insert(id);
                    }
                    if !text.is_empty() {
                        out.events.push(AgentEvent::TextDelta(text));
                    }
                }
                _ => {}
            },
            Incoming::Assistant {
                parent_tool_use_id: None,
                message_id,
                blocks,
                ..
            } => {
                // Text arrives as deltas, except for messages that never stream
                // (the output of local slash commands, model "<synthetic>").
                let streamed = message_id
                    .as_ref()
                    .is_some_and(|id| self.streamed_ids.contains(id));
                for b in blocks {
                    match b {
                        Block::Text(t) if !streamed && !t.is_empty() => {
                            self.start_text(&mut out);
                            out.events.push(AgentEvent::TextDelta(t));
                        }
                        Block::ToolUse { id, name, input } => {
                            if name == "Write"
                                && let Some(content) = plan_file_content(&input)
                            {
                                // The plan file is internal; the plan card shows it.
                                self.last_plan = Some(content);
                                continue;
                            }
                            self.tool_since_text = true;
                            // Questions and plans get their own cards, not a tool row;
                            // memory tools show as memory notices (from the tool call).
                            if matches!(name.as_str(), "AskUserQuestion" | "ExitPlanMode")
                                || name.starts_with(memory_tool::TOOL_PREFIX)
                            {
                                continue;
                            }
                            if self.open_tools.insert(id.clone()) {
                                out.events.push(AgentEvent::ToolStarted {
                                    summary: tool_summary(&name, &input, self.cwd.as_deref()),
                                    id,
                                    name,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            Incoming::User {
                parent_tool_use_id: None,
                blocks,
            } => {
                for b in blocks {
                    if let Block::ToolResult {
                        tool_use_id,
                        content,
                        is_error,
                    } = b
                        && self.open_tools.remove(&tool_use_id)
                    {
                        out.events.push(AgentEvent::ToolFinished {
                            id: tool_use_id,
                            ok: !is_error,
                            output: content,
                        });
                    }
                }
            }
            Incoming::ControlRequest {
                request_id,
                request,
            } => match request {
                ControlRequest::CanUseTool(req) => self.open_card(request_id, *req, &mut out),
                ControlRequest::McpMessage {
                    server_name,
                    message,
                } => match &self.memory {
                    Some(server) if server_name == memory_tool::SERVER => {
                        let (response, change) = server.handle(&message);
                        out.replies
                            .push(protocol::mcp_response(&request_id, response));
                        if let Some(change) = change {
                            out.events.push(AgentEvent::Memory(change));
                        }
                    }
                    _ => out.replies.push(protocol::error_response(
                        &request_id,
                        &format!("Botcito has no MCP server named {server_name}"),
                    )),
                },
                ControlRequest::Other { subtype } => out.replies.push(protocol::error_response(
                    &request_id,
                    &format!("Botcito does not support the {subtype} request"),
                )),
            },
            Incoming::ControlResponse {
                request_id,
                response,
                error,
            } => {
                if self.init_request.as_deref() == Some(request_id.as_str()) && error.is_none() {
                    // Only commands and models are read; `account` is never touched.
                    let commands = protocol::parse_commands(&response["commands"]);
                    let models = protocol::parse_models(&response["models"]);
                    out.events.push(AgentEvent::Commands(commands));
                    out.events.push(AgentEvent::Models(models));
                } else if error.is_none() && request_id.starts_with("botcito-mode-") {
                    out.events
                        .push(AgentEvent::PermissionMode(self.mode.clone()));
                }
            }
            Incoming::CommandsChanged(commands) => out.events.push(AgentEvent::Commands(commands)),
            Incoming::ControlCancel { request_id } => {
                if self.pending.remove(&request_id).is_some() {
                    self.pending_order.retain(|p| p != &request_id);
                    out.events.push(AgentEvent::CardCancelled(request_id));
                }
            }
            Incoming::Result(r) => {
                for id in std::mem::take(&mut self.pending_order) {
                    self.pending.remove(&id);
                    out.events.push(AgentEvent::CardCancelled(id));
                }
                let stopped = self.interrupting
                    || r.terminal_reason
                        .as_deref()
                        .is_some_and(|t| t.starts_with("aborted"));
                for id in std::mem::take(&mut self.open_tools) {
                    out.events.push(AgentEvent::ToolFinished {
                        id,
                        ok: false,
                        output: String::new(),
                    });
                }
                if r.result
                    .as_deref()
                    .is_some_and(|t| t.contains(TERMINAL_ONLY))
                {
                    out.events.push(AgentEvent::TerminalOnly);
                }
                // A rejected API key: the user must fix it in Options.
                if r.is_error
                    && (r.api_error_status == Some(401)
                        || r.result
                            .as_deref()
                            .is_some_and(|t| t.contains("Invalid API key")))
                {
                    out.events.push(AgentEvent::Setup(
                        crate::claude::setup::SetupProblem::InvalidApiKey,
                    ));
                    self.interrupting = false;
                    self.text_in_turn = false;
                    self.tool_since_text = false;
                    return out;
                }
                out.events.push(if !r.is_error {
                    AgentEvent::TurnDone
                } else if stopped {
                    AgentEvent::TurnStopped
                } else {
                    let msg = r
                        .result
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| (!r.errors.is_empty()).then(|| r.errors.join("\n")))
                        .unwrap_or(r.subtype);
                    AgentEvent::TurnFailed(msg)
                });
                self.interrupting = false;
                self.text_in_turn = false;
                self.tool_since_text = false;
            }
            _ => {}
        }
        out
    }

    /// A new text block: separate it from earlier text of the same turn.
    fn start_text(&mut self, out: &mut Output) {
        if self.text_in_turn && !self.tool_since_text {
            out.events.push(AgentEvent::TextDelta("\n\n".into()));
        }
        self.text_in_turn = true;
        self.tool_since_text = false;
    }

    fn open_card(&mut self, id: CardId, req: ToolRequest, out: &mut Output) {
        // Claude writes its plan to a file before ExitPlanMode; the CLI's own
        // UI never asks about that, so neither do we.
        if self.is_plan_file_write(&req) {
            out.replies.push(protocol::permission_response(
                &id,
                protocol::allow(&req.input),
                req.tool_use_id.as_deref(),
            ));
            return;
        }
        let (event, pending) = match req.tool_name.as_str() {
            "AskUserQuestion" => {
                let questions = parse_questions(&req.input);
                if questions.is_empty() {
                    out.replies.push(undecodable(&id, &req));
                    return;
                }
                (
                    AgentEvent::Question(QuestionCard {
                        id: id.clone(),
                        questions: questions.clone(),
                    }),
                    Pending::Question { req, questions },
                )
            }
            "ExitPlanMode" => {
                let plan = req
                    .input
                    .get("plan")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| self.last_plan.clone())
                    .unwrap_or_default();
                (
                    AgentEvent::Plan(PlanCard {
                        id: id.clone(),
                        plan,
                    }),
                    Pending::Plan { req },
                )
            }
            _ => {
                if req.tool_name.is_empty() {
                    out.replies.push(undecodable(&id, &req));
                    return;
                }
                (
                    AgentEvent::Permission(PermissionCard {
                        id: id.clone(),
                        summary: tool_summary(&req.tool_name, &req.input, self.cwd.as_deref()),
                        tool_name: req
                            .display_name
                            .clone()
                            .unwrap_or_else(|| req.tool_name.clone()),
                        description: req.description.clone(),
                        decision_reason: req.decision_reason.clone(),
                        blocked_path: req.blocked_path.clone(),
                    }),
                    Pending::Permission { req },
                )
            }
        };
        self.pending.insert(id.clone(), pending);
        self.pending_order.push(id);
        out.events.push(event);
    }
}

/// What Claude Code says for commands that only work in its terminal UI.
const TERMINAL_ONLY: &str = "isn't available in this environment";

impl SessionState {
    fn is_plan_file_write(&self, req: &ToolRequest) -> bool {
        let Some(plans) = &self.plans_dir else {
            return false;
        };
        if !matches!(req.tool_name.as_str(), "Write" | "Edit" | "MultiEdit") {
            return false;
        }
        let Some(path) = req.input.get("file_path").and_then(Value::as_str) else {
            return false;
        };
        let path = std::path::Path::new(path);
        let parent = path
            .parent()
            .map(|p| p.to_string_lossy().replace('/', "\\"));
        let plans = plans.to_string_lossy().replace('/', "\\");
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            && parent.is_some_and(|p| {
                p.trim_end_matches('\\')
                    .eq_ignore_ascii_case(plans.trim_end_matches('\\'))
            })
    }
}

/// Claude Code's plan folder: `<CLAUDE_CONFIG_DIR or ~\.claude>\plans`.
pub fn default_plans_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude")))
        .map(|d| d.join("plans"))
}

fn denial(what: &str, feedback: Option<String>) -> String {
    match feedback {
        Some(f) if !f.trim().is_empty() => format!("The user {what} and said:\n{}", f.trim()),
        _ => format!("The user {what}."),
    }
}

fn undecodable(id: &str, req: &ToolRequest) -> String {
    protocol::permission_response(
        id,
        protocol::deny("Botcito could not show this request."),
        req.tool_use_id.as_deref(),
    )
}

/// A suggestion re-scoped to this session only.
fn session_scoped(s: &Value) -> Value {
    let mut s = s.clone();
    if let Some(obj) = s.as_object_mut() {
        obj.insert("destination".into(), Value::String("session".into()));
    }
    s
}

fn parse_questions(input: &Value) -> Vec<Question> {
    input
        .get("questions")
        .and_then(Value::as_array)
        .map(|qs| {
            qs.iter()
                .filter_map(|q| {
                    let question = q.get("question")?.as_str()?.to_string();
                    Some(Question {
                        question,
                        header: q.get("header").and_then(Value::as_str).map(str::to_owned),
                        options: q
                            .get("options")
                            .and_then(Value::as_array)
                            .map(|os| {
                                os.iter()
                                    .filter_map(|o| {
                                        Some((
                                            o.get("label")?.as_str()?.to_string(),
                                            o.get("description")
                                                .and_then(Value::as_str)
                                                .map(str::to_owned),
                                        ))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        multi: q
                            .get("multiSelect")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The content of a Write to Claude's plan folder (`...\plans\*.md`).
fn plan_file_content(input: &Value) -> Option<String> {
    let path = input
        .get("file_path")?
        .as_str()?
        .replace('/', "\\")
        .to_ascii_lowercase();
    if path.contains("\\plans\\") && path.ends_with(".md") {
        input.get("content")?.as_str().map(str::to_owned)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude::protocol::parse_line;
    use crate::claude::protocol::tests::{claude_lines, fixtures};

    fn replay(fixture: &str) -> (SessionState, Vec<AgentEvent>, Vec<String>) {
        let mut s = SessionState::new(Some("C:\\Users\\user\\work".into()), None);
        let mut events = Vec::new();
        let mut replies = Vec::new();
        for line in claude_lines(fixture) {
            let out = s.feed(parse_line(line).unwrap());
            events.extend(out.events);
            replies.extend(out.replies);
        }
        (s, events, replies)
    }

    fn text(events: &[AgentEvent]) -> String {
        events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::TextDelta(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    fn last(events: &[AgentEvent]) -> &AgentEvent {
        events.last().unwrap()
    }

    /// The answer we sent in the recording to the first control request.
    fn recorded_answer(fixture: &str, nth: usize) -> Value {
        let line = fixture
            .lines()
            .filter_map(|l| l.strip_prefix(">> "))
            .filter(|l| l.contains("control_response"))
            .nth(nth)
            .unwrap();
        serde_json::from_str::<Value>(line).unwrap()["response"]["response"].clone()
    }

    #[test]
    fn every_fixture_ends_its_turn() {
        for (name, f) in fixtures() {
            let (_, events, _) = replay(f);
            assert!(
                matches!(
                    last(&events),
                    AgentEvent::TurnDone
                        | AgentEvent::TurnFailed(_)
                        | AgentEvent::TurnStopped
                        | AgentEvent::Setup(_)
                ),
                "{name}: {:?}",
                last(&events)
            );
            assert!(
                events.iter().any(|e| matches!(e, AgentEvent::Ready { .. })),
                "{name}: no Ready"
            );
        }
    }

    #[test]
    fn read_streams_text_and_a_tool_card() {
        let (_, events, replies) = replay(include_str!("fixtures/read.ndjson"));
        assert!(replies.is_empty());
        assert!(events.iter().any(|e| matches!(e,
            AgentEvent::ToolStarted { name, summary, .. } if name == "Read" && summary == "notes.txt")));
        assert!(events.iter().any(|e| matches!(e,
            AgentEvent::ToolFinished { ok: true, output, .. } if output.contains("hello file"))));
        assert!(text(&events).contains("hello file"));
        assert_eq!(last(&events), &AgentEvent::TurnDone);
    }

    #[test]
    fn plain_reply_has_no_tools() {
        let (_, events, _) = replay(include_str!("fixtures/nopersist.ndjson"));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolStarted { .. }))
        );
        assert!(text(&events).to_lowercase().contains("ok"));
    }

    #[test]
    fn write_permission_card() {
        let (_, events, _) = replay(include_str!("fixtures/perm-allow.ndjson"));
        let card = events
            .iter()
            .find_map(|e| match e {
                AgentEvent::Permission(c) => Some(c),
                _ => None,
            })
            .unwrap();
        assert_eq!(card.tool_name, "Write");
        assert_eq!(card.summary, "hello.txt");
    }

    #[test]
    fn bash_permission_answers_match_the_recording() {
        for (fixture, answer) in [
            (
                include_str!("fixtures/bash-session.ndjson"),
                CardAnswer::AllowForSession,
            ),
            (
                include_str!("fixtures/bash-deny.ndjson"),
                CardAnswer::Deny {
                    feedback: Some("do not touch files.".into()),
                },
            ),
        ] {
            let mut s = SessionState::new(Some("C:\\Users\\user\\work".into()), None);
            let mut card = None;
            for line in claude_lines(fixture) {
                for e in s.feed(parse_line(line).unwrap()).events {
                    if let AgentEvent::Permission(c) = e {
                        card.get_or_insert(c);
                    }
                }
                if let Some(c) = &card
                    && s.has_open_cards()
                {
                    assert_eq!(
                        c.summary,
                        if fixture.contains("spike2") {
                            "echo spike2 > out2.txt"
                        } else {
                            "echo spike > out.txt"
                        }
                    );
                    let ours: Value =
                        serde_json::from_str(&s.answer(&c.id, answer.clone())[0]).unwrap();
                    let ours = &ours["response"]["response"];
                    let rec = recorded_answer(fixture, 0);
                    assert_eq!(ours["behavior"], rec["behavior"]);
                    assert_eq!(ours["toolUseID"], rec["toolUseID"]);
                    if rec["behavior"] == "allow" {
                        assert_eq!(ours["updatedPermissions"], rec["updatedPermissions"]);
                        assert_eq!(ours["updatedInput"], rec["updatedInput"]);
                    } else {
                        assert!(
                            ours["message"]
                                .as_str()
                                .unwrap()
                                .contains("do not touch files.")
                        );
                    }
                    break;
                }
            }
            assert!(card.is_some());
        }
    }

    #[test]
    fn question_answers_match_the_recording() {
        for (fixture, picks) in [
            (
                include_str!("fixtures/ask-single.ndjson"),
                vec![vec!["Red".to_string()]],
            ),
            (
                include_str!("fixtures/ask-multi.ndjson"),
                vec![vec!["Apple".to_string(), "Banana".to_string()]],
            ),
        ] {
            let mut s = SessionState::new(None, None);
            for line in claude_lines(fixture) {
                let out = s.feed(parse_line(line).unwrap());
                if let Some(AgentEvent::Question(q)) = out.events.first() {
                    assert_eq!(q.questions.len(), 1);
                    assert_eq!(q.questions[0].options.len(), 3);
                    assert_eq!(q.questions[0].multi, picks[0].len() > 1);
                    let ours: Value = serde_json::from_str(
                        &s.answer(&q.id, CardAnswer::Answers(picks.clone()))[0],
                    )
                    .unwrap();
                    assert_eq!(ours["response"]["response"], recorded_answer(fixture, 0));
                    break;
                }
            }
        }
    }

    #[test]
    fn plan_card_takes_the_plan_file_text() {
        let (_, events, _) = replay(include_str!("fixtures/plan-reject.ndjson"));
        let plan = events
            .iter()
            .find_map(|e| match e {
                AgentEvent::Plan(p) => Some(p),
                _ => None,
            })
            .unwrap();
        assert!(plan.plan.contains("plan2.txt"), "{}", plan.plan);
    }

    #[test]
    fn interrupt_ends_as_stopped() {
        let (_, events, _) = replay(include_str!("fixtures/interrupt.ndjson"));
        assert_eq!(last(&events), &AgentEvent::TurnStopped);
    }

    #[test]
    fn api_error_fails_the_turn() {
        let (_, events, _) = replay(include_str!("fixtures/error.ndjson"));
        assert!(
            matches!(last(&events), AgentEvent::TurnFailed(m) if m.contains("not-a-real-model-xyz"))
        );
    }

    #[test]
    fn local_command_output_is_shown() {
        let (_, events, _) = replay(include_str!("fixtures/slash-context.ndjson"));
        assert!(text(&events).contains("Context Usage"));
        assert!(!events.contains(&AgentEvent::TerminalOnly));
        assert_eq!(last(&events), &AgentEvent::TurnDone);
    }

    #[test]
    fn interactive_only_command_is_flagged() {
        let (_, events, _) = replay(include_str!("fixtures/slash-help.ndjson"));
        assert!(text(&events).contains("isn't available"));
        assert!(events.contains(&AgentEvent::TerminalOnly));
    }

    #[test]
    fn initialize_answer_gives_commands_and_models() {
        let mut s = SessionState::new(None, None);
        let line: Value = serde_json::from_str(&s.initialize()).unwrap();
        assert_eq!(line["request"]["subtype"], "initialize");
        // The recording used the id "botcito-init-1", which is what we send first.
        assert_eq!(line["request_id"], "botcito-init-1");
        let resp = claude_lines(include_str!("fixtures/initialize.ndjson"))
            .next()
            .unwrap();
        let out = s.feed(parse_line(resp).unwrap());
        assert!(
            matches!(&out.events[0], AgentEvent::Commands(c) if c.iter().any(|c| c.name == "context"))
        );
        assert!(matches!(&out.events[1], AgentEvent::Models(m) if !m.is_empty()));
    }

    #[test]
    fn plan_mode_writes_plan_files_and_approval_leaves_plan_mode() {
        let fixture = include_str!("fixtures/plan-approve.ndjson");
        let mut s = SessionState::new(
            Some(r"C:\Users\user\work".into()),
            Some(r"C:\Users\user\.claude\plans".into()),
        );
        let mut auto = Vec::new();
        let mut plan = None;
        for line in claude_lines(fixture) {
            let out = s.feed(parse_line(line).unwrap());
            auto.extend(out.replies);
            for e in out.events {
                if let AgentEvent::Plan(p) = e {
                    plan = Some(p);
                }
            }
            if plan.is_some() {
                break;
            }
        }
        // The plan file Write was allowed without a card.
        assert!(auto.iter().any(|r| r.contains(r#""behavior":"allow""#)));
        assert_eq!(s.mode(), "plan");
        let plan = plan.unwrap();
        assert!(plan.plan.contains("plan.txt"));
        let lines = s.answer(&plan.id, CardAnswer::ApprovePlan);
        assert_eq!(lines.len(), 2);
        let back: Value = serde_json::from_str(&lines[1]).unwrap();
        assert_eq!(back["request"]["subtype"], "set_permission_mode");
        assert_eq!(back["request"]["mode"], "default");
        assert_eq!(s.mode(), "default");
    }

    #[test]
    fn rejected_api_key_becomes_a_setup_card() {
        let (_, events, _) = replay(include_str!("fixtures/apikey-fake.ndjson"));
        assert_eq!(
            last(&events),
            &AgentEvent::Setup(crate::claude::setup::SetupProblem::InvalidApiKey)
        );
    }

    #[test]
    fn unknown_control_request_gets_an_error_reply() {
        let mut s = SessionState::new(None, None);
        let out = s.feed(
            parse_line(r#"{"type":"control_request","request_id":"x9","request":{"subtype":"mcp_message"}}"#)
                .unwrap(),
        );
        assert!(out.events.is_empty());
        assert_eq!(out.replies.len(), 1);
        let v: Value = serde_json::from_str(&out.replies[0]).unwrap();
        assert_eq!(v["response"]["subtype"], "error");
        assert_eq!(v["response"]["request_id"], "x9");
    }

    fn memory_server(name: &str) -> (MemoryServer, PathBuf) {
        let root = crate::pet_data::tests::temp_root(name);
        let server = MemoryServer {
            pet: crate::pet_data::PetData::new(&root, "otto"),
            today: || "2026-12-17".into(),
        };
        (server, root)
    }

    /// Replays a fixture, answering its MCP messages with `server`.
    fn replay_with(fixture: &str, server: MemoryServer) -> (Vec<AgentEvent>, Vec<String>) {
        let mut s =
            SessionState::new(Some("C:\\Users\\user\\work".into()), None).with_memory(server);
        let mut events = Vec::new();
        let mut replies = Vec::new();
        for line in claude_lines(fixture) {
            let out = s.feed(parse_line(line).unwrap());
            events.extend(out.events);
            replies.extend(out.replies);
        }
        (events, replies)
    }

    #[test]
    fn memory_fixture_saves_through_pet_data() {
        let fixture = include_str!("fixtures/mcp-remember.ndjson");
        let (server, root) = memory_server("fixture");
        let pet = server.pet.clone();
        let (events, replies) = replay_with(fixture, server);
        // One answer per mcp_message, with the same ids and shapes we recorded.
        let recorded: Vec<Value> = fixture
            .lines()
            .filter_map(|l| l.strip_prefix(">> "))
            .filter(|l| l.contains("mcp_response"))
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect();
        assert_eq!(replies.len(), recorded.len());
        for (ours, theirs) in replies.iter().zip(&recorded) {
            let ours: Value = serde_json::from_str(ours).unwrap();
            assert_eq!(
                ours["response"]["request_id"],
                theirs["response"]["request_id"]
            );
            assert_eq!(ours["response"]["subtype"], "success");
            let (a, b) = (
                &ours["response"]["response"]["mcp_response"],
                &theirs["response"]["response"]["mcp_response"],
            );
            assert_eq!(a["id"], b["id"]);
            assert_eq!(a.get("error").is_some(), b.get("error").is_some());
        }
        let tools_list: Value = serde_json::from_str(&replies[2]).unwrap();
        let tools = &tools_list["response"]["response"]["mcp_response"]["result"]["tools"];
        assert_eq!(tools[0]["name"], "remember");
        assert_eq!(tools[1]["name"], "forget");
        // The save is a memory event, not a tool card.
        let changes: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::Memory(c) => Some(c),
                _ => None,
            })
            .collect();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, crate::pet_data::MemoryChangeKind::Saved);
        assert_eq!(changes[0].line.date, "2026-12-17");
        assert!(changes[0].line.text.contains("Toto"));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolStarted { .. }))
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::ToolFinished { .. }))
        );
        assert_eq!(events.last(), Some(&AgentEvent::TurnDone));
        assert!(pet.memory().memory().lines[0].text.contains("Toto"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn memory_messages_are_refused_without_a_server() {
        // A temporary conversation has no memory server.
        let (_, events, replies) = replay(include_str!("fixtures/mcp-remember.ndjson"));
        assert_eq!(replies.len(), 4);
        for r in &replies {
            let v: Value = serde_json::from_str(r).unwrap();
            assert_eq!(v["response"]["subtype"], "error");
        }
        assert!(!events.iter().any(|e| matches!(e, AgentEvent::Memory(_))));
        // Another server name is refused too.
        let (server, _) = memory_server("other");
        let mut s = SessionState::new(None, None).with_memory(server);
        let out = s.feed(
            parse_line(r#"{"type":"control_request","request_id":"m1","request":{"subtype":"mcp_message","server_name":"other","message":{"jsonrpc":"2.0","id":0,"method":"initialize"}}}"#)
                .unwrap(),
        );
        let v: Value = serde_json::from_str(&out.replies[0]).unwrap();
        assert_eq!(v["response"]["subtype"], "error");
    }

    #[test]
    fn cancel_removes_the_card() {
        let mut s = SessionState::new(None, None);
        let line = claude_lines(include_str!("fixtures/perm-allow.ndjson"))
            .find(|l| l.contains("control_request"))
            .unwrap();
        let out = s.feed(parse_line(line).unwrap());
        let AgentEvent::Permission(c) = &out.events[0] else {
            panic!()
        };
        let out = s.feed(Incoming::ControlCancel {
            request_id: c.id.clone(),
        });
        assert_eq!(out.events, vec![AgentEvent::CardCancelled(c.id.clone())]);
        assert!(s.answer(&c.id, CardAnswer::AllowOnce).is_empty());
    }
}
