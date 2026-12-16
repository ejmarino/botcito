//! State machine of one Claude Code process: turns protocol lines into
//! [`AgentEvent`]s for the chat window and builds the lines we send back.
//! Pure (no I/O), so it can be tested by replaying the recorded fixtures.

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
    streamed_this_message: bool,
    interrupting: bool,
    next_request: u64,
}

impl SessionState {
    pub fn new(cwd: Option<PathBuf>) -> Self {
        Self {
            cwd,
            ..Default::default()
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

    /// The reply line for the user's answer to an open card. `None` when the
    /// card is no longer open.
    pub fn answer(&mut self, id: &str, answer: CardAnswer) -> Option<String> {
        let pending = self.pending.remove(id)?;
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
                    CardAnswer::ApprovePlan => protocol::allow(&req.input),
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
        Some(protocol::permission_response(
            id,
            decision,
            req.tool_use_id.as_deref(),
        ))
    }

    /// Feeds one parsed stdout line.
    pub fn feed(&mut self, msg: Incoming) -> Output {
        let mut out = Output::default();
        match msg {
            Incoming::Init(init) => out.events.push(AgentEvent::Ready {
                session_id: init.session_id,
                model: init.model,
                permission_mode: init.permission_mode,
            }),
            Incoming::Stream {
                parent_tool_use_id: None,
                event,
            } => match event {
                StreamEvent::MessageStart => self.streamed_this_message = false,
                StreamEvent::ThinkingStart { .. } => out.events.push(AgentEvent::Thinking),
                StreamEvent::TextStart { .. } => self.start_text(&mut out),
                StreamEvent::TextDelta { text, .. } => {
                    self.streamed_this_message = true;
                    if !text.is_empty() {
                        out.events.push(AgentEvent::TextDelta(text));
                    }
                }
                _ => {}
            },
            Incoming::Assistant {
                parent_tool_use_id: None,
                blocks,
            } => {
                for b in blocks {
                    match b {
                        Block::Text(t) if !self.streamed_this_message && !t.is_empty() => {
                            self.start_text(&mut out);
                            out.events.push(AgentEvent::TextDelta(t));
                        }
                        Block::ToolUse { id, name, input } => {
                            if name == "Write"
                                && let Some(content) = plan_file_content(&input)
                            {
                                self.last_plan = Some(content);
                            }
                            self.tool_since_text = true;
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
                ControlRequest::Other { subtype } => out.replies.push(protocol::error_response(
                    &request_id,
                    &format!("Botcito does not support the {subtype} request"),
                )),
            },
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
        let mut s = SessionState::new(Some("C:\\Users\\user\\work".into()));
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
                    AgentEvent::TurnDone | AgentEvent::TurnFailed(_) | AgentEvent::TurnStopped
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
            let mut s = SessionState::new(Some("C:\\Users\\user\\work".into()));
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
                        serde_json::from_str(&s.answer(&c.id, answer.clone()).unwrap()).unwrap();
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
            let mut s = SessionState::new(None);
            for line in claude_lines(fixture) {
                let out = s.feed(parse_line(line).unwrap());
                if let Some(AgentEvent::Question(q)) = out.events.first() {
                    assert_eq!(q.questions.len(), 1);
                    assert_eq!(q.questions[0].options.len(), 3);
                    assert_eq!(q.questions[0].multi, picks[0].len() > 1);
                    let ours: Value = serde_json::from_str(
                        &s.answer(&q.id, CardAnswer::Answers(picks.clone())).unwrap(),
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
    fn unknown_control_request_gets_an_error_reply() {
        let mut s = SessionState::new(None);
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

    #[test]
    fn cancel_removes_the_card() {
        let mut s = SessionState::new(None);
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
        assert!(s.answer(&c.id, CardAnswer::AllowOnce).is_none());
    }
}
