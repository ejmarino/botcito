//! Cards for Claude's requests: tool permissions, questions (AskUserQuestion)
//! and plan approval (ExitPlanMode). A card stays in the conversation after it
//! is answered, collapsed to one line that says what the user chose.

use super::agent::{AgentEvent, CardAnswer, CardId, PermissionCard, PlanCard, QuestionCard};
use super::backend::Command;
use super::input::{InputEvent, TextInput};
use super::{ChatView, Piece, Status, markdown, select, text_button, theme};
use crate::i18n::{t, tf};
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, Entity, FontWeight, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    px,
};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub enum CardState {
    Open,
    /// Answered; the text says what the user chose.
    Answered(String),
    Cancelled,
}

#[derive(Clone)]
pub enum CardKind {
    Permission(PermissionCard),
    Question {
        card: QuestionCard,
        /// Chosen option indexes, per question.
        picks: Vec<Vec<usize>>,
        /// The "Other" field of each question.
        others: Vec<Entity<TextInput>>,
    },
    Plan(PlanCard),
}

#[derive(Clone)]
pub struct CardPiece {
    pub id: CardId,
    pub kind: CardKind,
    pub state: CardState,
    /// Optional note sent with Deny / Keep planning.
    pub feedback: Entity<TextInput>,
}

impl ChatView {
    /// A permission, question or plan request arrived: add its card.
    pub(super) fn open_card(&mut self, ev: AgentEvent, cx: &mut Context<Self>) {
        let feedback = cx.new(|cx| TextInput::new(t("chat.card.feedback"), cx));
        let (id, kind) = match ev {
            AgentEvent::Permission(c) => (c.id.clone(), CardKind::Permission(c)),
            AgentEvent::Plan(c) => (c.id.clone(), CardKind::Plan(c)),
            AgentEvent::Question(c) => {
                let others: Vec<_> = c
                    .questions
                    .iter()
                    .map(|_| cx.new(|cx| TextInput::new(t("chat.card.other"), cx)))
                    .collect();
                for (qi, o) in others.iter().enumerate() {
                    let id = c.id.clone();
                    self.card_subs.push(cx.subscribe(
                        o,
                        move |this, _, ev: &InputEvent, cx| match ev {
                            InputEvent::Submit(text) => {
                                this.submit_question(&id, Some((qi, text.clone())), cx)
                            }
                            InputEvent::Edited => this.note_typing(),
                            InputEvent::Menu(_) => {}
                        },
                    ));
                }
                (
                    c.id.clone(),
                    CardKind::Question {
                        picks: vec![Vec::new(); c.questions.len()],
                        others,
                        card: c,
                    },
                )
            }
            _ => return,
        };
        {
            let id = id.clone();
            self.card_subs.push(cx.subscribe(
                &feedback,
                move |this, _, ev: &InputEvent, cx| match ev {
                    InputEvent::Submit(text) => this.reject_card(&id, Some(text.clone()), cx),
                    InputEvent::Edited => this.note_typing(),
                    InputEvent::Menu(_) => {}
                },
            ));
        }
        let card = CardPiece {
            id,
            kind,
            state: CardState::Open,
            feedback,
        };
        if let Some(m) = self.streaming() {
            m.pieces.push(Piece::Card(Box::new(card)));
        } else {
            // A request outside a reply (should not happen): still show it.
            let mut m = super::Message::pet(String::new(), Vec::new(), Status::Streaming);
            m.pieces.push(Piece::Card(Box::new(card)));
            self.messages.push(m);
        }
        // A card waiting for an answer shows the pet idle (owner decision).
        self.settle_anim(Instant::now());
        cx.notify();
    }

    fn card_mut(&mut self, id: &str) -> Option<&mut CardPiece> {
        self.messages.iter_mut().rev().find_map(|m| {
            m.pieces.iter_mut().find_map(|p| match p {
                Piece::Card(c) if c.id == id => Some(c.as_mut()),
                _ => None,
            })
        })
    }

    pub(super) fn open_cards(&self) -> usize {
        self.messages
            .iter()
            .flat_map(|m| &m.pieces)
            .filter(|p| matches!(p, Piece::Card(c) if c.state == CardState::Open))
            .count()
    }

    /// Sends the answer and collapses the card.
    pub(super) fn answer_card(
        &mut self,
        id: &str,
        answer: CardAnswer,
        summary: String,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.card_mut(id) else {
            return;
        };
        if card.state != CardState::Open {
            return;
        }
        card.state = CardState::Answered(summary);
        self.command(Command::Answer(id.to_string(), answer));
        self.settle_anim(Instant::now());
        cx.notify();
    }

    pub(super) fn cancel_card(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(card) = self.card_mut(id)
            && card.state == CardState::Open
        {
            card.state = CardState::Cancelled;
        }
        self.settle_anim(Instant::now());
        cx.notify();
    }

    /// Deny (permission) or Keep planning (plan), with the feedback text.
    fn reject_card(&mut self, id: &str, text: Option<String>, cx: &mut Context<Self>) {
        let Some(card) = self.card_mut(id) else {
            return;
        };
        let typed = text.unwrap_or_else(|| card.feedback.read(cx).text().to_string());
        let feedback = Some(typed.trim().to_string()).filter(|s| !s.is_empty());
        let (answer, summary) = match &card.kind {
            CardKind::Permission(_) => (CardAnswer::Deny { feedback }, t("chat.card.denied")),
            CardKind::Plan(_) => (
                CardAnswer::KeepPlanning { feedback },
                t("chat.card.kept_planning"),
            ),
            CardKind::Question { .. } => {
                (CardAnswer::Deny { feedback: None }, t("chat.card.skipped"))
            }
        };
        let id = id.to_string();
        self.answer_card(&id, answer, summary, cx);
    }

    fn toggle_pick(&mut self, id: &str, qi: usize, oi: usize, cx: &mut Context<Self>) {
        if let Some(CardPiece {
            kind: CardKind::Question { card, picks, .. },
            state: CardState::Open,
            ..
        }) = self.card_mut(id)
            && let (Some(q), Some(p)) = (card.questions.get(qi), picks.get_mut(qi))
        {
            if q.multi {
                if let Some(at) = p.iter().position(|x| *x == oi) {
                    p.remove(at);
                } else {
                    p.push(oi);
                    p.sort_unstable();
                }
            } else {
                *p = vec![oi];
            }
            cx.notify();
        }
    }

    /// Sends the answers of a question card. `typed` is an "Other" field that
    /// was just submitted with Enter (its field is already empty).
    fn submit_question(
        &mut self,
        id: &str,
        typed: Option<(usize, String)>,
        cx: &mut Context<Self>,
    ) {
        let Some(CardPiece {
            kind:
                CardKind::Question {
                    card,
                    picks,
                    others,
                },
            state: CardState::Open,
            ..
        }) = self.card_mut(id).cloned()
        else {
            return;
        };
        let mut answers = Vec::new();
        for (qi, q) in card.questions.iter().enumerate() {
            let mut a: Vec<String> = picks[qi]
                .iter()
                .filter_map(|oi| q.options.get(*oi).map(|o| o.0.clone()))
                .collect();
            let other = match &typed {
                Some((i, text)) if *i == qi => text.clone(),
                _ => others[qi].read(cx).text().to_string(),
            };
            if !other.trim().is_empty() {
                a.push(other.trim().to_string());
            }
            answers.push(a);
        }
        if answers.iter().all(Vec::is_empty) {
            return;
        }
        let summary = tf(
            "chat.card.answered",
            &[(
                "answers",
                &answers
                    .iter()
                    .map(|a| a.join(", "))
                    .collect::<Vec<_>>()
                    .join(" · "),
            )],
        );
        self.answer_card(id, CardAnswer::Answers(answers), summary, cx);
    }

    /// The card's element.
    pub(super) fn card_view(
        &self,
        ix: usize,
        pi: usize,
        card: &CardPiece,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = match &card.kind {
            CardKind::Permission(p) => tf(
                "chat.card.permission.title",
                &[("pet", &self.pet.display_name), ("tool", &p.tool_name)],
            ),
            CardKind::Question { .. } => tf(
                "chat.card.question.title",
                &[("pet", &self.pet.display_name)],
            ),
            CardKind::Plan(_) => t("chat.card.plan.title"),
        };
        if card.state != CardState::Open {
            let (mark, text, color) = match &card.state {
                CardState::Answered(s) => ("✓", s.clone(), theme::muted()),
                _ => ("–", t("chat.card.cancelled"), theme::muted()),
            };
            let detail = match &card.kind {
                CardKind::Permission(p) if !p.summary.is_empty() => {
                    format!("{} {}", p.tool_name, p.summary)
                }
                CardKind::Permission(p) => p.tool_name.clone(),
                _ => title,
            };
            return div()
                .w_full()
                .flex()
                .gap(px(8.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::hairline())
                .text_size(px(12.5))
                .text_color(color)
                .child(div().flex_none().child(mark))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(detail),
                )
                .into_any_element();
        }
        let id = card.id.clone();
        let mut body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme::accent())
            .bg(theme::surface())
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title));
        let key = |n: &str| SharedString::from(format!("card-{n}-{ix}-{pi}"));
        match &card.kind {
            CardKind::Permission(p) => {
                if !p.summary.is_empty() {
                    body = body.child(
                        div()
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(6.))
                            .bg(theme::code_bg())
                            .font_family("Cascadia Mono")
                            .text_size(px(12.5))
                            .child(p.summary.clone()),
                    );
                }
                if let Some(d) = p.description.as_ref().filter(|d| **d != p.summary) {
                    body = body.child(div().text_color(theme::muted()).child(d.clone()));
                }
                if let Some(r) = &p.decision_reason {
                    body = body.child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme::muted())
                            .child(tf("chat.card.reason", &[("reason", r)])),
                    );
                }
                let (a, b, c) = (id.clone(), id.clone(), id.clone());
                body = body
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(
                                accent_button(key("allow"), t("chat.card.allow_once")).on_click(
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.answer_card(
                                            &a,
                                            CardAnswer::AllowOnce,
                                            t("chat.card.allowed_once"),
                                            cx,
                                        )
                                    }),
                                ),
                            )
                            .child(
                                text_button(key("session"), t("chat.card.allow_session"))
                                    .tab_index(5)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.answer_card(
                                            &b,
                                            CardAnswer::AllowForSession,
                                            t("chat.card.allowed_session"),
                                            cx,
                                        )
                                    })),
                            )
                            .child(
                                text_button(key("deny"), t("chat.card.deny"))
                                    .tab_index(5)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.reject_card(&c, None, cx)
                                    })),
                            ),
                    )
                    .child(field(card.feedback.clone()));
            }
            CardKind::Question {
                card: q,
                picks,
                others,
            } => {
                for (qi, question) in q.questions.iter().enumerate() {
                    let mut block = div().flex().flex_col().gap(px(6.));
                    if let Some(h) = &question.header {
                        block = block.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme::muted())
                                .child(h.to_uppercase()),
                        );
                    }
                    block = block.child(div().child(question.question.clone()));
                    for (oi, (label, desc)) in question.options.iter().enumerate() {
                        let on = picks[qi].contains(&oi);
                        let mark = match (question.multi, on) {
                            (true, true) => "☑",
                            (true, false) => "☐",
                            (false, true) => "◉",
                            (false, false) => "○",
                        };
                        let id = id.clone();
                        block = block.child(
                            div()
                                .id(key(&format!("opt-{qi}-{oi}")))
                                .tab_index(5)
                                .flex()
                                .gap(px(8.))
                                .px(px(8.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(if on {
                                    theme::accent()
                                } else {
                                    theme::control_border()
                                })
                                .cursor(CursorStyle::PointingHand)
                                .hover(|s| s.bg(theme::hover()))
                                .focus_visible(|s| s.border_color(theme::accent()))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.toggle_pick(&id, qi, oi, cx)
                                }))
                                .child(div().flex_none().child(mark))
                                .child(div().flex().flex_col().child(label.clone()).children(
                                    desc.as_ref().filter(|d| *d != label).map(|d| {
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme::muted())
                                            .child(d.clone())
                                    }),
                                )),
                        );
                    }
                    block = block.child(field(others[qi].clone()));
                    body = body.child(block);
                }
                let (a, b) = (id.clone(), id.clone());
                body = body.child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            accent_button(key("submit"), t("chat.card.submit")).on_click(
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.submit_question(&a, None, cx)
                                }),
                            ),
                        )
                        .child(
                            text_button(key("skip"), t("chat.card.skip"))
                                .tab_index(5)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.reject_card(&b, None, cx)
                                })),
                        ),
                );
            }
            CardKind::Plan(p) => {
                let plan = if p.plan.trim().is_empty() {
                    t("chat.card.plan.empty")
                } else {
                    p.plan.clone()
                };
                body = body.child(
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(8.))
                        .bg(theme::ground())
                        .child(markdown::render(
                            &plan,
                            &mut select::Runs {
                                view: cx.entity(),
                                msg: ix,
                                piece: pi,
                                next: 0,
                                selection: self.selection.as_ref(),
                                texts: self.run_texts.clone(),
                            },
                        )),
                );
                let (a, b) = (id.clone(), id.clone());
                body = body
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                accent_button(key("approve"), t("chat.card.approve")).on_click(
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.answer_card(
                                            &a,
                                            CardAnswer::ApprovePlan,
                                            t("chat.card.approved"),
                                            cx,
                                        )
                                    }),
                                ),
                            )
                            .child(
                                text_button(key("keep"), t("chat.card.keep_planning"))
                                    .tab_index(5)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.reject_card(&b, None, cx)
                                    })),
                            ),
                    )
                    .child(field(card.feedback.clone()));
            }
        }
        body.into_any_element()
    }
}

/// A small bordered text field around a `TextInput`.
fn field(input: Entity<TextInput>) -> impl IntoElement {
    div()
        .w_full()
        .px(px(10.))
        .py(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::control_border())
        .bg(theme::ground())
        .text_size(px(13.))
        .child(input)
}

/// The main button of a card.
fn accent_button(id: SharedString, label: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .tab_index(5)
        .px(px(12.))
        .py(px(5.))
        .rounded(px(6.))
        .border_1()
        .border_color(gpui::transparent_black())
        .bg(theme::accent())
        .text_color(theme::on_accent())
        .text_size(px(13.))
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(theme::accent_hover()))
        .focus_visible(|s| s.border_color(theme::ink()))
        .child(label)
}
