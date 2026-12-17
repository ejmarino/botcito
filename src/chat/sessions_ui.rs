//! Conversations: the history list, temporary conversations, resuming a
//! saved one, and "Continue in terminal".

use super::history::{self, PastItem};
use super::input::{InputEvent, TextInput};
use super::{
    ChatView, Message, Piece, Status, ToolPiece, ToolState, bar_button, text_button, theme,
};
use crate::app::AppState;
use crate::claude::setup::{self, SetupProblem};
use crate::i18n::{t, tf};
use crate::pet_view::Anim;
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, Focusable, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::*, px,
};
use std::path::PathBuf;

/// The conversation shown in the chat window.
#[derive(Debug, Clone)]
pub struct Current {
    /// Claude Code session id.
    pub id: String,
    pub temporary: bool,
    /// Has messages, so (re)starting `claude` must resume it.
    pub started: bool,
    /// The user removed it from the list: do not add it back.
    pub forgotten: bool,
}

impl Current {
    pub fn new(temporary: bool) -> Self {
        Self {
            id: crate::claude::runner::new_session_id(),
            temporary,
            started: false,
            forgotten: false,
        }
    }
}

/// "5 min ago" style label for a Unix time.
pub fn ago(then: u64, now: u64) -> String {
    let s = now.saturating_sub(then);
    match s {
        0..60 => t("chat.time.now"),
        60..3600 => tf("chat.time.minutes", &[("n", &(s / 60).to_string())]),
        3600..86_400 => tf("chat.time.hours", &[("n", &(s / 3600).to_string())]),
        _ => tf("chat.time.days", &[("n", &(s / 86_400).to_string())]),
    }
}

impl ChatView {
    /// Messages of the greeting only (the first message).
    fn reset_messages(&mut self) {
        self.messages.truncate(1);
        self.selection = None;
        self.last_user = None;
        self.model = None;
    }

    /// Starts a new, empty conversation in the current folder.
    pub(super) fn new_conversation(
        &mut self,
        temporary: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn_active {
            return;
        }
        self.current = Current::new(temporary);
        self.history_open = false;
        self.reset_messages();
        self.set_anim(Anim::Rest);
        self.open_session(window, cx);
        cx.notify();
    }

    /// Opens a saved conversation: its folder, its past messages, and a
    /// session that resumes it.
    pub(super) fn open_saved(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn_active {
            return;
        }
        let Some(saved) = self.store.get(id).cloned() else {
            return;
        };
        self.history_open = false;
        self.reset_messages();
        self.cwd = saved.folder.clone();
        self.current = Current {
            id: saved.id.clone(),
            temporary: false,
            started: true,
            forgotten: false,
        };
        self.set_anim(Anim::Rest);
        let Some(path) = history::find_transcript(&saved.id) else {
            // Claude Code no longer has it: offer a new conversation here.
            self.session = None;
            self.events_task = None;
            self.messages
                .push(Message::setup(SetupProblem::SessionGone));
            cx.notify();
            return;
        };
        let past = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| history::read_transcript(&text, Some(&saved.folder)));
        match past {
            Some(past) if !past.is_empty() => {
                for m in past {
                    self.messages.push(past_message(m));
                }
            }
            _ => {
                let mut note = Message::pet(String::new(), Vec::new(), Status::Done);
                note.pieces.push(Piece::Note(t("chat.history.no_messages")));
                self.messages.push(note);
            }
        }
        self.open_session(window, cx);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// What the chat opens with: the latest saved conversation if it was used
    /// in the last hours, otherwise a new one.
    pub(super) fn open_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self
            .store
            .default_session(history::now())
            .filter(|s| s.folder.is_dir())
        {
            Some(s) => self.open_saved(&s.id, window, cx),
            None => {
                self.current = Current::new(false);
                self.open_session(window, cx);
            }
        }
    }

    /// A message is being sent: list or bump the conversation.
    pub(super) fn note_sent(&mut self, text: &str) {
        if self.current.temporary {
            return;
        }
        if !self.current.forgotten {
            let pet = self.pet.data_id();
            self.store
                .touch(&self.current.id, text, &self.cwd, &pet, history::now());
        }
        self.current.started = true;
    }

    /// Whether "Continue in terminal" can be offered now.
    pub(super) fn can_continue_in_terminal(&self) -> bool {
        !self.current.temporary && self.current.started && !self.turn_active
    }

    /// Ends Botcito's own `claude` for this conversation and opens it in a
    /// terminal with `claude --resume <id>`. A later message here resumes it.
    pub(super) fn continue_in_terminal(&mut self, cx: &mut Context<Self>) {
        if !self.can_continue_in_terminal() {
            return;
        }
        // Dropping the session ends its process (two writers on one session
        // would corrupt it).
        self.session = None;
        self.events_task = None;
        let program = setup::resolve_binary(cx.global::<AppState>().config.claude.path.as_deref())
            .unwrap_or_else(|| PathBuf::from("claude"));
        let note = match crate::claude::process::open_terminal(
            &program,
            &["--resume", &self.current.id],
            &self.cwd,
        ) {
            Ok(()) => t("chat.terminal.note"),
            Err(e) => tf("chat.terminal.failed", &[("error", &e.to_string())]),
        };
        let mut m = Message::pet(String::new(), Vec::new(), Status::Done);
        m.pieces.push(Piece::Note(note));
        self.messages.push(m);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn start_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let title = self
            .store
            .get(id)
            .map(|s| s.title.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| TextInput::new(t("chat.history.rename"), cx));
        input.update(cx, |i, cx| i.set_text(title, window, cx));
        let sub = cx.subscribe(&input, {
            let id = id.to_string();
            move |this, _, ev: &InputEvent, cx| {
                if let InputEvent::Submit(text) = ev {
                    this.store.rename(&id, text);
                    this.rename = None;
                    cx.notify();
                }
            }
        });
        window.focus(&input.focus_handle(cx), cx);
        self.rename = Some((id.to_string(), input, sub));
        cx.notify();
    }

    fn remove_saved(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.remove(id);
        if self.current.id == id {
            self.current.forgotten = true;
        }
        cx.notify();
    }

    /// The history panel, over the conversation.
    pub(super) fn history_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = history::now();
        let mut list = div()
            .id("history-list")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(10.))
            .pb(px(10.));
        let sessions = self.store.list();
        if sessions.is_empty() {
            list = list.child(
                div()
                    .px(px(6.))
                    .py(px(8.))
                    .text_color(theme::muted())
                    .child(t("chat.history.empty")),
            );
        }
        for s in sessions {
            let current = s.id == self.current.id;
            let id = s.id.clone();
            let folder = s
                .folder
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| s.folder.to_string_lossy().to_string());
            let title: AnyElement = if let Some((rid, input, _)) = &self.rename
                && *rid == s.id
            {
                div()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(theme::accent())
                    .bg(theme::ground())
                    .child(input.clone())
                    .into_any_element()
            } else {
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(s.title.clone())
                    .into_any_element()
            };
            let (open_id, rename_id, remove_id) = (id.clone(), id.clone(), id.clone());
            list = list.child(
                div()
                    .id(SharedString::from(format!("hist-{id}")))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if current {
                        theme::accent()
                    } else {
                        theme::hairline()
                    })
                    .bg(theme::surface())
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.bg(theme::hover()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if this.rename.is_none() {
                            this.open_saved(&open_id, window, cx)
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(title)
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::muted())
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(if current {
                                        format!(
                                            "{folder} · {} · {}",
                                            ago(s.last_active, now),
                                            t("chat.history.current")
                                        )
                                    } else {
                                        format!("{folder} · {}", ago(s.last_active, now))
                                    }),
                            ),
                    )
                    .child(
                        small_button(format!("ren-{id}"), "✎")
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                this.start_rename(&rename_id, window, cx)
                            })),
                    )
                    .child(
                        small_button(format!("del-{id}"), "✕")
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                this.remove_saved(&remove_id, cx)
                            })),
                    ),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::ground())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.))
                    .py(px(10.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t("chat.history.title")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                text_button("hist-new".into(), t("chat.history.new")).on_click(
                                    cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.new_conversation(false, window, cx)
                                    }),
                                ),
                            )
                            .child(
                                text_button("hist-temp".into(), t("chat.history.new_temp"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.new_conversation(true, window, cx)
                                    })),
                            ),
                    ),
            )
            .child(list)
            .into_any_element()
    }

    /// Top-bar buttons for conversations (history, continue in terminal).
    pub(super) fn session_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self.can_continue_in_terminal() {
            out.push(
                bar_button("terminal", 96, "icons/terminal.svg")
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.continue_in_terminal(cx)),
                    )
                    .into_any_element(),
            );
        }
        out.push(
            bar_button("history", 97, "icons/history.svg")
                .when(self.history_open, |s| s.bg(theme::hover()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.history_open = !this.history_open;
                    this.rename = None;
                    cx.notify();
                }))
                .into_any_element(),
        );
        out
    }

    /// "Temporary" badge next to the folder.
    pub(super) fn temp_badge(&self) -> Option<AnyElement> {
        self.current.temporary.then(|| {
            div()
                .flex_none()
                .px(px(6.))
                .py(px(1.))
                .rounded(px(5.))
                .border_1()
                .border_color(theme::control_border())
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(t("chat.temp.badge"))
                .into_any_element()
        })
    }
}

fn small_button(id: String, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .flex_none()
        .size(px(24.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(theme::muted())
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(theme::hover()))
        .child(label)
}

/// A message read from a transcript, as shown in the chat.
fn past_message(m: history::PastMessage) -> Message {
    if m.user {
        let text = m
            .items
            .iter()
            .filter_map(|i| match i {
                PastItem::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        return Message::user(text);
    }
    let mut msg = Message::pet(String::new(), Vec::new(), Status::Done);
    for (n, item) in m.items.into_iter().enumerate() {
        msg.pieces.push(match item {
            PastItem::Text(t) => Piece::Text(t),
            // Memory tool uses show as notices (without Undo); refused ones not at all.
            PastItem::Tool { name, summary, ok }
                if name.starts_with(crate::claude::memory_tool::TOOL_PREFIX) =>
            {
                if !ok {
                    continue;
                }
                let kind = if name.ends_with(crate::claude::memory_tool::FORGET) {
                    crate::pet_data::MemoryChangeKind::Forgotten
                } else {
                    crate::pet_data::MemoryChangeKind::Saved
                };
                Piece::Memory(super::memory_notice::MemoryNotice {
                    change: crate::pet_data::MemoryChange {
                        pet: String::new(),
                        kind,
                        line: crate::pet_data::MemoryLine {
                            date: String::new(),
                            text: summary,
                        },
                        position: 0,
                    },
                    state: super::memory_notice::NoticeState::Past,
                })
            }
            PastItem::Tool { name, summary, ok } => Piece::Tool(ToolPiece {
                id: format!("past-{n}"),
                name,
                summary,
                state: if ok {
                    ToolState::Done
                } else {
                    ToolState::Failed
                },
                output: String::new(),
                expanded: false,
            }),
        });
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ago_labels() {
        crate::i18n::set_language("en");
        assert_eq!(ago(100, 130), t("chat.time.now"));
        assert!(ago(0, 125).contains('2'));
        assert!(ago(0, 7200).contains('2'));
        assert!(ago(0, 3 * 86_400).contains('3'));
    }

    #[test]
    fn past_memory_tool_uses_become_notices_without_undo() {
        let text = [
            r#"{"type":"user","message":{"role":"user","content":"remember my dog"}}"#,
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"mcp__botcito__remember","input":{"fact":"Dog is Toto"}}]}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"Saved"}]}}"#,
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t2","name":"mcp__botcito__remember","input":{"fact":"password: x"}}]}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"Not saved"}]}}"#,
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Done."}]}}"#,
        ]
        .join("
");
        let past = history::read_transcript(&text, None).unwrap();
        let msg = past_message(past.into_iter().nth(1).unwrap());
        let notices: Vec<_> = msg
            .pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Memory(n) => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].change.line.text, "Dog is Toto");
        assert_eq!(
            notices[0].state,
            super::super::memory_notice::NoticeState::Past
        );
        assert!(!msg.pieces.iter().any(|p| matches!(p, Piece::Tool(_))));
    }
}
