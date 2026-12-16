//! Where the pet's replies come from. The chat window only talks to the
//! [`ChatBackend`] trait, so a real LLM can replace [`StubBackend`] without
//! touching the UI.

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::App;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Pet,
}

/// One finished turn of the conversation, as sent to the backend.
#[derive(Debug, Clone)]
pub struct Turn {
    pub role: Role,
    pub text: String,
}

/// Pieces of a reply, streamed back to the chat window.
#[derive(Debug, Clone)]
pub enum ReplyEvent {
    /// More Markdown text to append to the reply.
    Delta(String),
    /// Buttons the user can press to answer (their label is sent as the message).
    Options(Vec<String>),
    /// The reply is complete.
    Done,
    /// The reply failed; the text explains why. (The stub never fails; real
    /// backends will.)
    #[allow(dead_code)]
    Error(String),
}

pub trait ChatBackend {
    /// Starts a reply to the conversation so far (the last turn is the user's).
    fn reply(
        &self,
        pet_name: &str,
        history: &[Turn],
        cx: &mut App,
    ) -> UnboundedReceiver<ReplyEvent>;
}

/// Offline stand-in until an LLM is connected: canned Markdown replies,
/// streamed word by word after a short "thinking" pause.
pub struct StubBackend;

impl ChatBackend for StubBackend {
    fn reply(
        &self,
        pet_name: &str,
        history: &[Turn],
        cx: &mut App,
    ) -> UnboundedReceiver<ReplyEvent> {
        let (tx, rx) = unbounded();
        let last = history
            .iter()
            .rev()
            .find(|t| t.role == Role::User)
            .map(|t| t.text.to_lowercase())
            .unwrap_or_default();
        let (text, options) = canned_reply(pet_name, &last);
        let executor = cx.background_executor().clone();
        cx.background_executor()
            .spawn(async move {
                executor.timer(Duration::from_millis(700)).await;
                let mut chunk = String::new();
                for word in text.split_inclusive(' ') {
                    chunk.push_str(word);
                    if chunk.len() > 12 {
                        if tx
                            .unbounded_send(ReplyEvent::Delta(std::mem::take(&mut chunk)))
                            .is_err()
                        {
                            return;
                        }
                        executor.timer(Duration::from_millis(35)).await;
                    }
                }
                if !chunk.is_empty() {
                    let _ = tx.unbounded_send(ReplyEvent::Delta(chunk));
                }
                if !options.is_empty() {
                    let _ = tx.unbounded_send(ReplyEvent::Options(options));
                }
                let _ = tx.unbounded_send(ReplyEvent::Done);
            })
            .detach();
        rx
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
