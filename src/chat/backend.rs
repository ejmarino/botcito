//! Where the pet's replies come from. The chat window opens a [`Session`]
//! through the [`ChatBackend`] trait and talks to it with [`Command`]s; the
//! backend answers with [`AgentEvent`]s. The real backend drives Claude Code
//! (`crate::claude::runner`); [`StubBackend`] is the offline stand-in used by
//! tests and `BOTCITO_CHAT_STUB=1` debug runs.

use super::agent::{AgentEvent, CardAnswer, CardId};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::App;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Pet,
}

/// What a session is started with.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub pet_name: String,
    /// The pet's data id (personality and memory folder).
    pub pet_id: String,
    /// Personality used while the user has not saved one.
    pub personality_seed: String,
    /// Working folder.
    pub cwd: PathBuf,
    /// Claude session id (new, or one to continue).
    pub session_id: String,
    /// Continue the conversation `session_id` (it has messages already).
    pub resume: bool,
    /// Not saved to disk by Claude Code; it cannot be resumed later.
    pub temporary: bool,
    pub model: Option<String>,
    pub permission_mode: Option<String>,
}

/// What the chat window asks of a session.
#[derive(Debug, Clone)]
pub enum Command {
    Send(String),
    Answer(CardId, CardAnswer),
    Interrupt,
    SetModel(String),
    SetPermissionMode(String),
}

/// The chat window's end of a session. Dropping it ends the session (and
/// its process).
pub struct Session {
    cmds: UnboundedSender<Command>,
}

impl Session {
    pub fn new(cmds: UnboundedSender<Command>) -> Self {
        Self { cmds }
    }

    /// Returns false when the session has ended.
    pub fn command(&self, c: Command) -> bool {
        self.cmds.unbounded_send(c).is_ok()
    }
}

pub trait ChatBackend {
    /// Opens a session. Setup problems arrive as [`AgentEvent::Setup`].
    fn open(&self, cfg: SessionConfig, cx: &mut App) -> (Session, UnboundedReceiver<AgentEvent>);
}

/// Offline stand-in: canned Markdown replies, streamed word by word after a
/// short "thinking" pause.
pub struct StubBackend;

impl ChatBackend for StubBackend {
    fn open(&self, cfg: SessionConfig, cx: &mut App) -> (Session, UnboundedReceiver<AgentEvent>) {
        let (cmd_tx, mut cmd_rx) = unbounded::<Command>();
        let (tx, rx) = unbounded();
        let executor = cx.background_executor().clone();
        cx.background_executor()
            .spawn(async move {
                while let Some(cmd) = cmd_rx.next().await {
                    let Command::Send(text) = cmd else { continue };
                    executor.timer(Duration::from_millis(700)).await;
                    let (reply, options) = canned_reply(&cfg.pet_name, &text.to_lowercase());
                    let mut chunk = String::new();
                    for word in reply.split_inclusive(' ') {
                        chunk.push_str(word);
                        if chunk.len() > 12 {
                            if tx
                                .unbounded_send(AgentEvent::TextDelta(std::mem::take(&mut chunk)))
                                .is_err()
                            {
                                return;
                            }
                            executor.timer(Duration::from_millis(35)).await;
                        }
                    }
                    if !chunk.is_empty() {
                        let _ = tx.unbounded_send(AgentEvent::TextDelta(chunk));
                    }
                    if !options.is_empty() {
                        let _ = tx.unbounded_send(AgentEvent::Options(options));
                    }
                    let _ = tx.unbounded_send(AgentEvent::TurnDone);
                }
            })
            .detach();
        (Session::new(cmd_tx), rx)
    }
}

fn canned_reply(pet: &str, last: &str) -> (String, Vec<String>) {
    use crate::i18n::{t, tf};
    let notice = t("chat.stub.notice");
    if last.contains("plan") || last.contains("orden") || last.contains("organ") {
        let body = t("chat.stub.plan");
        return (
            format!("{body}\n\n_{notice}_"),
            vec![
                t("chat.stub.option_remind"),
                t("chat.stub.option_tomorrow"),
                t("chat.stub.option_no"),
            ],
        );
    }
    let body = tf("chat.stub.echo", &[("pet", pet), ("text", last.trim())]);
    (
        format!("{body}\n\n_{notice}_"),
        vec![t("chat.suggest.plan"), t("chat.suggest.joke")],
    )
}

/// The backend the chat uses: Claude Code, or the stub in debug builds run
/// with `BOTCITO_CHAT_STUB=1`.
pub fn default_backend() -> std::rc::Rc<dyn ChatBackend> {
    if cfg!(debug_assertions) && std::env::var_os("BOTCITO_CHAT_STUB").is_some() {
        std::rc::Rc::new(StubBackend)
    } else {
        std::rc::Rc::new(crate::claude::runner::ClaudeBackend)
    }
}
