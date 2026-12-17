//! The per-pet part of Options: personality, "what to remember" and memory.
//! See `openspec/changes/pet-personality-memory`. Edits apply from the next
//! conversation start; nothing here talks to a running conversation.

use super::{FONT, border, button, danger, divider, muted, surface, text_color};
use crate::app::AppState;
use crate::chat::input::{InputEvent, TextInput};
use crate::i18n::{t, tf};
use crate::pet_data::{Memory, MemoryState, PetData, Refusal, TEXT_LIMIT};
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, Focusable, FontWeight, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};

/// A pet whose texts can be edited here.
#[derive(Debug, Clone, PartialEq)]
pub struct PetEntry {
    /// Data id (folder under `pets\`).
    pub id: String,
    pub name: String,
    /// Personality used while none is saved.
    pub seed: String,
}

/// The bundled pets plus the current pet when it comes from a folder.
pub fn pet_entries(cx: &App) -> Vec<PetEntry> {
    let state = cx.global::<AppState>();
    let mut out: Vec<PetEntry> = crate::pet::bundled_ids()
        .map(|id| PetEntry {
            id: crate::pet_data::normalize_id(id),
            name: crate::pet::Pet::bundled_display_name(id),
            seed: crate::pet::Pet::bundled_personality(id),
        })
        .collect();
    let current = PetEntry {
        id: state.pet.data_id(),
        name: state.pet.display_name.clone(),
        seed: state.pet.personality_seed(),
    };
    match out.iter_mut().find(|e| e.id == current.id) {
        // A folder pet with a bundled id shares its data; show its own seed.
        Some(e) if state.config.pet_dir.is_some() => *e = current,
        Some(_) => {}
        None => out.push(current),
    }
    out
}

/// Characters left before the limit (negative when over it).
pub fn chars_left(text: &str) -> i64 {
    TEXT_LIMIT as i64 - text.chars().count() as i64
}

pub struct PetSection {
    selected: String,
    personality: Entity<TextInput>,
    remember: Entity<TextInput>,
    /// The line being edited: (index, input).
    line_edit: Option<(usize, Entity<TextInput>)>,
    confirm_clear: bool,
    /// Result of the last action: (text, is error).
    notice: Option<(String, bool)>,
    _subs: Vec<Subscription>,
}

impl PetSection {
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let personality = cx.new(|cx| {
            let mut i = TextInput::new(t("options.pets.personality"), cx);
            i.enter_is_newline = true;
            i
        });
        let remember = cx.new(|cx| {
            let mut i = TextInput::new(t("options.pets.remember_placeholder"), cx);
            i.enter_is_newline = true;
            i
        });
        // Typing re-renders Options, for the character counters.
        let subs = vec![
            cx.observe(&personality, |_, _, cx| cx.notify()),
            cx.observe(&remember, |_, _, cx| cx.notify()),
        ];
        let selected = cx.global::<AppState>().pet.data_id();
        let mut s = Self {
            selected,
            personality,
            remember,
            line_edit: None,
            confirm_clear: false,
            notice: None,
            _subs: subs,
        };
        s.load(window, cx);
        s
    }

    fn entry(&self, cx: &App) -> PetEntry {
        let entries = pet_entries(cx);
        entries
            .iter()
            .find(|e| e.id == self.selected)
            .cloned()
            .unwrap_or_else(|| entries[0].clone())
    }

    fn data(&self) -> PetData {
        PetData::open(&self.selected)
    }

    /// Fills the fields with the selected pet's texts.
    fn load<V: 'static>(&mut self, window: &mut Window, cx: &mut Context<V>) {
        let entry = self.entry(cx);
        let data = self.data();
        let personality = data.personality().unwrap_or(entry.seed);
        let remember = data.remember_text().unwrap_or_default();
        self.personality
            .update(cx, |i, cx| i.set_text(personality, window, cx));
        self.remember
            .update(cx, |i, cx| i.set_text(remember, window, cx));
        self.line_edit = None;
        self.confirm_clear = false;
    }

    pub fn select<V: 'static>(&mut self, id: String, window: &mut Window, cx: &mut Context<V>) {
        self.selected = id;
        self.notice = None;
        self.load(window, cx);
        cx.notify();
    }

    fn save_text<V: 'static>(&mut self, personality: bool, cx: &mut Context<V>) {
        let input = if personality {
            &self.personality
        } else {
            &self.remember
        };
        let text = input.read(cx).text().to_string();
        if chars_left(&text) < 0 {
            self.notice = Some((t("options.pets.too_long_error"), true));
            cx.notify();
            return;
        }
        let data = self.data();
        let r = if personality {
            data.set_personality(Some(&text))
        } else {
            data.set_remember_text(Some(&text))
        };
        self.notice = Some(match r {
            Ok(()) => (t("options.pets.saved"), false),
            Err(e) => (
                tf("options.pets.save_error", &[("error", &e.to_string())]),
                true,
            ),
        });
        cx.notify();
    }

    fn restore_text<V: 'static>(
        &mut self,
        personality: bool,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let data = self.data();
        let r = if personality {
            data.set_personality(None)
        } else {
            data.set_remember_text(None)
        };
        self.notice = Some(match r {
            Ok(()) => (t("options.pets.restored"), false),
            Err(e) => (
                tf("options.pets.save_error", &[("error", &e.to_string())]),
                true,
            ),
        });
        let entry = self.entry(cx);
        let (input, text) = if personality {
            (&self.personality, entry.seed)
        } else {
            (&self.remember, String::new())
        };
        input.update(cx, |i, cx| i.set_text(text, window, cx));
        cx.notify();
    }

    fn change_memory<V: 'static>(
        &mut self,
        f: impl FnOnce(&mut Memory) -> Result<(), Refusal>,
        cx: &mut Context<V>,
    ) -> bool {
        let r = self.data().change_memory(|m| {
            let r = f(m);
            let ok = r.is_ok();
            (r, ok)
        });
        let ok = matches!(r, Ok(Ok(())));
        self.notice = match r {
            Ok(Ok(())) => None,
            Ok(Err(refusal)) => Some((refusal_text(&refusal), true)),
            Err(e) => Some((
                tf("options.pets.save_error", &[("error", &e.to_string())]),
                true,
            )),
        };
        cx.notify();
        ok
    }

    fn start_edit<V: 'static>(
        &mut self,
        index: usize,
        text: String,
        on: impl Fn(&mut V) -> &mut PetSection + Copy + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let input = cx.new(|cx| TextInput::new(String::new(), cx));
        input.update(cx, |i, cx| i.set_text(text, window, cx));
        // Enter saves the line. The input empties itself on Enter, so put
        // the text back first.
        let sub = cx.subscribe_in(
            &input,
            window,
            move |v, input, ev: &InputEvent, window, cx| {
                if let InputEvent::Submit(text) = ev {
                    let text = text.clone();
                    input.update(cx, |i, cx| i.set_text(text, window, cx));
                    on(v).save_edit(cx);
                }
            },
        );
        self._subs.push(sub);
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.line_edit = Some((index, input));
        self.confirm_clear = false;
        cx.notify();
    }

    fn save_edit<V: 'static>(&mut self, cx: &mut Context<V>) {
        let Some((index, input)) = self.line_edit.clone() else {
            return;
        };
        let text = input.read(cx).text().to_string();
        if self.change_memory(|m| m.edit(index, &text).map(|_| ()), cx) {
            self.line_edit = None;
        }
    }

    /// The section's rows.
    pub fn render<V: 'static>(
        &mut self,
        cx: &mut Context<V>,
        on: impl Fn(&mut V) -> &mut PetSection + Copy + 'static,
    ) -> Vec<AnyElement> {
        let entry = self.entry(cx);
        let data = self.data();
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(
            div()
                .pt_4()
                .pb_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t("options.pets.title"))
                .into_any_element(),
        );
        // Pet picker.
        let picker = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(pet_entries(cx).into_iter().map(|e| {
                let id = e.id.clone();
                button(
                    SharedString::from(format!("pet-pick-{}", e.id)),
                    e.name.clone(),
                    e.id == self.selected,
                    cx.listener(move |v, _: &ClickEvent, window, cx| {
                        on(v).select(id.clone(), window, cx)
                    }),
                )
            }));
        out.push(super::row(t("options.pets.pet"), picker).into_any_element());

        // Personality and "what to remember".
        for personality in [true, false] {
            let (label, help, input, saved) = if personality {
                (
                    t("options.pets.personality"),
                    tf("options.pets.personality_help", &[("pet", &entry.name)]),
                    self.personality.clone(),
                    data.personality().is_some(),
                )
            } else {
                (
                    t("options.pets.remember"),
                    tf("options.pets.remember_help", &[("pet", &entry.name)]),
                    self.remember.clone(),
                    data.remember_text().is_some(),
                )
            };
            let left = chars_left(input.read(cx).text());
            let counter = if left >= 0 {
                div()
                    .text_color(muted())
                    .child(tf("options.pets.chars_left", &[("n", &left.to_string())]))
            } else {
                div()
                    .text_color(danger())
                    .child(tf("options.pets.too_long", &[("n", &(-left).to_string())]))
            };
            let which = if personality {
                "personality"
            } else {
                "remember"
            };
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_2()
                    .border_b_1()
                    .border_color(divider())
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(div().text_color(text_color()).child(label))
                            .children((!saved).then(|| {
                                div()
                                    .text_size(px(12.))
                                    .text_color(muted())
                                    .child(t("options.pets.default_badge"))
                            })),
                    )
                    .child(div().text_size(px(12.)).text_color(muted()).child(help))
                    .child(
                        div()
                            .id(SharedString::from(format!("pet-field-{which}")))
                            .min_h(px(64.))
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(if left < 0 { danger() } else { border() })
                            .bg(surface())
                            .font_family(FONT)
                            .cursor_text()
                            // A click anywhere in the box puts the cursor in the text.
                            .on_mouse_down(gpui::MouseButton::Left, {
                                let input = input.clone();
                                move |_, window, cx| {
                                    let focus = input.read(cx).focus_handle(cx);
                                    window.focus(&focus, cx);
                                }
                            })
                            .child(input),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .text_size(px(12.))
                            .child(counter)
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(button(
                                        SharedString::from(format!("pet-restore-{which}")),
                                        t("options.pets.restore"),
                                        false,
                                        cx.listener(move |v, _: &ClickEvent, window, cx| {
                                            on(v).restore_text(personality, window, cx)
                                        }),
                                    ))
                                    .child(button(
                                        SharedString::from(format!("pet-save-{which}")),
                                        t("options.pets.save"),
                                        false,
                                        cx.listener(move |v, _: &ClickEvent, _, cx| {
                                            on(v).save_text(personality, cx)
                                        }),
                                    )),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if let Some((text, error)) = &self.notice {
            out.push(
                div()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(if *error { danger() } else { super::accent() })
                    .child(text.clone())
                    .into_any_element(),
            );
        }

        out.extend(self.memory_rows(&entry, &data, cx, on));
        out
    }

    fn memory_rows<V: 'static>(
        &mut self,
        entry: &PetEntry,
        data: &PetData,
        cx: &mut Context<V>,
        on: impl Fn(&mut V) -> &mut PetSection + Copy + 'static,
    ) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let path = data.memory_path();
        let file_exists = path.exists();
        let state = data.memory();
        let has_lines = !matches!(&state, MemoryState::Ok(m) if m.is_empty());
        out.push(
            div()
                .flex()
                .justify_between()
                .items_center()
                .pt_3()
                .pb_1()
                .child(
                    div()
                        .text_color(text_color())
                        .child(t("options.memory.title")),
                )
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .children(file_exists.then(|| {
                            let p = path.clone();
                            button(
                                "memory-open",
                                t("options.memory.open_file"),
                                false,
                                move |_, _, cx| cx.open_with_system(&p),
                            )
                        }))
                        .children((has_lines && !self.confirm_clear).then(|| {
                            button(
                                "memory-clear",
                                t("options.memory.clear"),
                                false,
                                cx.listener(move |v, _: &ClickEvent, _, cx| {
                                    let s = on(v);
                                    s.confirm_clear = true;
                                    s.line_edit = None;
                                    cx.notify();
                                }),
                            )
                        })),
                )
                .into_any_element(),
        );
        out.push(
            div()
                .pb_1()
                .text_size(px(12.))
                .text_color(muted())
                .child(tf(
                    "options.memory.privacy",
                    &[
                        ("pet", &entry.name),
                        ("path", &data.dir().display().to_string()),
                    ],
                ))
                .into_any_element(),
        );
        if self.confirm_clear {
            out.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .py_2()
                    .text_size(px(12.5))
                    .child(
                        div()
                            .text_color(danger())
                            .child(tf("options.memory.clear_confirm", &[("pet", &entry.name)])),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .flex_none()
                            .child(button(
                                "memory-clear-no",
                                t("options.memory.cancel"),
                                false,
                                cx.listener(move |v, _: &ClickEvent, _, cx| {
                                    on(v).confirm_clear = false;
                                    cx.notify();
                                }),
                            ))
                            .child(button(
                                "memory-clear-yes",
                                t("options.memory.clear_yes"),
                                true,
                                cx.listener(move |v, _: &ClickEvent, _, cx| {
                                    let s = on(v);
                                    s.confirm_clear = false;
                                    s.notice = match s.data().reset_memory(&Memory::default()) {
                                        Ok(()) => Some((t("options.memory.cleared"), false)),
                                        Err(e) => Some((
                                            tf(
                                                "options.pets.save_error",
                                                &[("error", &e.to_string())],
                                            ),
                                            true,
                                        )),
                                    };
                                    cx.notify();
                                }),
                            )),
                    )
                    .into_any_element(),
            );
        }
        let memory = match state {
            MemoryState::Ok(m) => m,
            MemoryState::Unreadable(error) => {
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_2()
                        .text_size(px(12.5))
                        .child(div().text_color(danger()).child(tf(
                            "options.memory.unreadable",
                            &[
                                ("pet", &entry.name),
                                (
                                    "error",
                                    &if error == crate::pet_data::NOT_UTF8 {
                                        t("options.memory.not_utf8")
                                    } else {
                                        error
                                    },
                                ),
                            ],
                        )))
                        .child(div().flex().child(button(
                            "memory-reset",
                            t("options.memory.reset"),
                            false,
                            cx.listener(move |v, _: &ClickEvent, _, cx| {
                                let s = on(v);
                                s.notice = match s.data().reset_memory(&Memory::default()) {
                                    Ok(()) => Some((t("options.memory.cleared"), false)),
                                    Err(e) => Some((
                                        tf("options.pets.save_error", &[("error", &e.to_string())]),
                                        true,
                                    )),
                                };
                                cx.notify();
                            }),
                        )))
                        .into_any_element(),
                );
                return out;
            }
        };
        if memory.is_empty() {
            out.push(
                div()
                    .py_2()
                    .text_size(px(12.5))
                    .text_color(muted())
                    .child(tf("options.memory.empty", &[("pet", &entry.name)]))
                    .into_any_element(),
            );
            return out;
        }
        let (loaded, left) = memory.loaded();
        let loaded = loaded.len();
        for (i, line) in memory.lines.iter().enumerate() {
            let editing = self
                .line_edit
                .as_ref()
                .filter(|(ix, _)| *ix == i)
                .map(|(_, input)| input.clone());
            let mut r = div()
                .flex()
                .items_center()
                .gap_2()
                .py_1()
                .border_b_1()
                .border_color(divider())
                .text_size(px(12.5))
                .child(
                    div()
                        .flex_none()
                        .w(px(78.))
                        .text_color(muted())
                        .child(line.date.clone()),
                );
            match editing {
                Some(input) => {
                    r = r
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(border())
                                .bg(surface())
                                .child(input),
                        )
                        .child(button(
                            SharedString::from(format!("memory-cancel-{i}")),
                            t("options.memory.cancel"),
                            false,
                            cx.listener(move |v, _: &ClickEvent, _, cx| {
                                on(v).line_edit = None;
                                cx.notify();
                            }),
                        ))
                        .child(button(
                            SharedString::from(format!("memory-save-{i}")),
                            t("options.pets.save"),
                            true,
                            cx.listener(move |v, _: &ClickEvent, _, cx| on(v).save_edit(cx)),
                        ));
                }
                None => {
                    let text = line.text.clone();
                    let target = line.clone();
                    r = r
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(if i < loaded { text_color() } else { muted() })
                                .child(line.text.clone()),
                        )
                        .children((i >= loaded).then(|| {
                            div()
                                .flex_none()
                                .text_size(px(11.))
                                .text_color(muted())
                                .child(t("options.memory.not_loaded"))
                        }))
                        .child(button(
                            SharedString::from(format!("memory-edit-{i}")),
                            t("options.memory.edit"),
                            false,
                            cx.listener(move |v, _: &ClickEvent, window, cx| {
                                on(v).start_edit(i, text.clone(), on, window, cx)
                            }),
                        ))
                        .child(button(
                            SharedString::from(format!("memory-delete-{i}")),
                            t("options.memory.delete"),
                            false,
                            cx.listener(move |v, _: &ClickEvent, _, cx| {
                                let target = target.clone();
                                on(v).change_memory(
                                    move |m| {
                                        m.remove_exact(&target);
                                        Ok(())
                                    },
                                    cx,
                                );
                            }),
                        ));
                }
            }
            out.push(r.into_any_element());
        }
        if left > 0 {
            out.push(
                div()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(muted())
                    .child(tf(
                        "options.memory.not_loaded_help",
                        &[("n", &left.to_string())],
                    ))
                    .into_any_element(),
            );
        }
        out
    }
}

fn refusal_text(r: &Refusal) -> String {
    t(match r {
        Refusal::Empty => "options.memory.empty_line",
        Refusal::TooLong => "chat.memory.refused.too_long",
        Refusal::MultiLine => "chat.memory.refused.multi_line",
        Refusal::Secret => "chat.memory.refused.secret",
        Refusal::Duplicate => "chat.memory.refused.duplicate",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter() {
        assert_eq!(chars_left(""), 4000);
        assert_eq!(chars_left(&"ñ".repeat(4000)), 0);
        assert_eq!(chars_left(&"x".repeat(5000)), -1000);
    }
}
