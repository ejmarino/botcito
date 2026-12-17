//! Model and permission mode pickers, and the "/" command list, all shown as
//! small popovers above the composer.

use super::agent::CommandInfo;
use super::backend::Command;
use super::input::MenuKey;
use super::{ChatView, text_button, theme};
use crate::i18n::{t, tf};
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::*, px,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Menu {
    Model,
    Mode,
    /// "Allow everything" needs a confirmation.
    ConfirmBypass,
}

/// Permission modes offered in the picker, in order.
pub const MODES: [&str; 4] = ["default", "acceptEdits", "plan", "bypassPermissions"];
/// Rows shown at once in the "/" list.
const SLASH_ROWS: usize = 8;

pub fn mode_label(mode: &str) -> String {
    if MODES.contains(&mode) {
        t(&format!("chat.mode.{mode}"))
    } else {
        mode.to_string()
    }
}

/// Indexes of the commands whose name contains `query` (case-insensitive):
/// names starting with it first, then the rest, each group alphabetical.
pub fn filter_commands(commands: &[CommandInfo], query: &str) -> Vec<usize> {
    let q = query.to_lowercase();
    let mut hits: Vec<(bool, &str, usize)> = commands
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let name = c.name.to_lowercase();
            name.contains(&q)
                .then(|| (!name.starts_with(&q), c.name.as_str(), i))
        })
        .collect();
    hits.sort();
    hits.into_iter().map(|(_, _, i)| i).collect()
}

impl ChatView {
    pub(super) fn model_label(&self) -> String {
        let by_value = |v: &str| self.models.iter().find(|m| m.value == v);
        if let Some(v) = &self.model_choice {
            return by_value(v).map_or_else(|| v.clone(), |m| m.display_name.clone());
        }
        if let Some(current) = &self.model {
            return self
                .models
                .iter()
                .find(|m| m.value != "default" && m.resolved.as_deref() == Some(current.as_str()))
                .map_or_else(|| current.clone(), |m| m.display_name.clone());
        }
        t("chat.model.default_label")
    }

    fn pick_model(&mut self, value: String, cx: &mut Context<Self>) {
        self.command(Command::SetModel(value.clone()));
        self.model_choice = Some(value.clone());
        crate::app::update_config(cx, |c| c.claude.default_model = Some(value));
        self.menu = None;
        cx.notify();
    }

    fn pick_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        if mode == "bypassPermissions" && self.menu != Some(Menu::ConfirmBypass) {
            self.menu = Some(Menu::ConfirmBypass);
            cx.notify();
            return;
        }
        self.command(Command::SetPermissionMode(mode.to_string()));
        self.permission_mode = mode.to_string();
        // Plan is a step of one task, not a default for new chats.
        if mode != "plan" {
            let m = mode.to_string();
            crate::app::update_config(cx, |c| c.claude.default_permission_mode = Some(m));
        }
        self.menu = None;
        cx.notify();
    }

    /// The two chips under the input.
    pub(super) fn picker_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chip = |id: &'static str, label: String, menu: Menu| {
            div()
                .id(id)
                .tab_index(3)
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(7.))
                .py(px(3.))
                .rounded(px(6.))
                .border_1()
                .border_color(gpui::transparent_black())
                .text_size(px(12.))
                .text_color(theme::muted())
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(theme::hover()))
                .focus_visible(|s| s.border_color(theme::accent()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.menu = if this.menu == Some(menu) {
                        None
                    } else {
                        Some(menu)
                    };
                    cx.notify();
                }))
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(div().flex_none().child("▾"))
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(2.))
            .min_w_0()
            .overflow_hidden()
            .child(chip("model-chip", self.model_label(), Menu::Model))
            .child(chip(
                "mode-chip",
                mode_label(&self.permission_mode),
                Menu::Mode,
            ))
            .into_any_element()
    }

    /// The open picker's popover, if any.
    pub(super) fn menu_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu?;
        let mut list = popover();
        match menu {
            Menu::Model => {
                for (i, m) in self.models.iter().enumerate() {
                    let value = m.value.clone();
                    let on = self.model_choice.as_deref() == Some(m.value.as_str());
                    list = list.child(
                        row(SharedString::from(format!("model-{i}")), on)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.pick_model(value.clone(), cx)
                            }))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(m.display_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::muted())
                                    .child(m.description.clone()),
                            ),
                    );
                }
            }
            Menu::Mode => {
                for mode in MODES {
                    let on = self.permission_mode == mode;
                    list = list.child(
                        row(SharedString::from(format!("mode-{mode}")), on)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.pick_mode(mode, cx)
                            }))
                            .child(mode_label(mode)),
                    );
                }
            }
            Menu::ConfirmBypass => {
                list = list
                    .p(px(12.))
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t("chat.mode.confirm.title")),
                    )
                    .child(div().child(tf(
                        "chat.mode.confirm.body",
                        &[("pet", &self.pet.display_name)],
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                text_button("bypass-yes".into(), t("chat.mode.confirm.yes"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.pick_mode("bypassPermissions", cx)
                                    })),
                            )
                            .child(
                                text_button("bypass-no".into(), t("chat.mode.confirm.no"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.menu = None;
                                        cx.notify();
                                    })),
                            ),
                    );
            }
        }
        Some(list.into_any_element())
    }

    /// The "/" list: Botcito's memory commands first, then Claude Code's
    /// (a Claude Code command with the same name as Botcito's is hidden).
    pub(super) fn slash_commands(&self) -> Vec<CommandInfo> {
        let mut all = super::memory_commands::list(&self.pet.display_name);
        all.extend(
            self.commands
                .iter()
                .filter(|c| !super::memory_commands::is_local(&c.name))
                .cloned(),
        );
        all
    }

    /// The "/" query being typed, when the command list should show.
    pub(super) fn slash_query(&self, cx: &gpui::App) -> Option<String> {
        let text = self.input.read(cx).text();
        let q = text.strip_prefix('/')?;
        if q.chars().any(char::is_whitespace) {
            return None;
        }
        if self.slash_dismissed.as_deref() == Some(text) {
            return None;
        }
        Some(q.to_string())
    }

    fn pick_slash(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.slash_commands().into_iter().nth(index) else {
            return;
        };
        let text = format!("/{} ", c.name);
        self.input.update(cx, |i, cx| i.set_text(text, window, cx));
        self.slash_ix = 0;
        cx.notify();
    }

    /// Up/Down/Enter/Tab while the "/" list is open.
    pub(super) fn on_menu_key(
        &mut self,
        key: MenuKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(q) = self.slash_query(cx) else {
            return;
        };
        let hits = filter_commands(&self.slash_commands(), &q);
        if hits.is_empty() {
            return;
        }
        match key {
            MenuKey::Up => self.slash_ix = self.slash_ix.saturating_sub(1),
            MenuKey::Down => self.slash_ix = (self.slash_ix + 1).min(hits.len() - 1),
            MenuKey::Pick => {
                let i = hits[self.slash_ix.min(hits.len() - 1)];
                self.pick_slash(i, window, cx);
            }
        }
        cx.notify();
    }

    /// The "/" list, if it should show.
    pub(super) fn slash_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let q = self.slash_query(cx)?;
        let commands = self.slash_commands();
        let hits = filter_commands(&commands, &q);
        let mut list = popover();
        if hits.is_empty() {
            return Some(
                list.child(
                    div()
                        .px(px(10.))
                        .py(px(6.))
                        .text_color(theme::muted())
                        .child(t("chat.slash.none")),
                )
                .into_any_element(),
            );
        }
        let sel = self.slash_ix.min(hits.len() - 1);
        // Keep the selected row in the visible window.
        let first = sel.saturating_sub(SLASH_ROWS - 1);
        for (n, &i) in hits.iter().enumerate().skip(first).take(SLASH_ROWS) {
            let c = &commands[i];
            let desc = c.description.lines().next().unwrap_or("").to_string();
            list = list.child(
                row(SharedString::from(format!("slash-{i}")), n == sel)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.pick_slash(i, window, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("/{}", c.name)),
                            )
                            .child(
                                div()
                                    .text_color(theme::muted())
                                    .child(c.argument_hint.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(desc),
                    ),
            );
        }
        if hits.len() > SLASH_ROWS {
            list = list.child(
                div()
                    .px(px(10.))
                    .pt(px(2.))
                    .text_size(px(11.5))
                    .text_color(theme::muted())
                    .child(tf("chat.slash.more", &[("n", &hits.len().to_string())])),
            );
        }
        Some(list.into_any_element())
    }
}

/// The floating box the menus live in (placed by the composer).
fn popover() -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .p(px(4.))
        .rounded(px(10.))
        .border_1()
        .border_color(theme::control_border())
        .bg(theme::surface())
        .shadow(vec![gpui::BoxShadow {
            color: theme::shadow(),
            offset: gpui::point(px(0.), px(4.)),
            blur_radius: px(12.),
            spread_radius: px(0.),
            inset: false,
        }])
        .text_size(px(13.))
}

fn row(id: SharedString, selected: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w_full()
        .flex()
        .flex_col()
        .px(px(10.))
        .py(px(5.))
        .rounded(px(6.))
        .cursor(CursorStyle::PointingHand)
        .when(selected, |s| s.bg(theme::hover()))
        .hover(|s| s.bg(theme::hover()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(name: &str) -> CommandInfo {
        CommandInfo {
            name: name.into(),
            description: String::new(),
            argument_hint: String::new(),
        }
    }

    #[test]
    fn filter_prefers_prefix_matches() {
        let cmds: Vec<_> = ["compact", "context", "config", "reconnect", "cost"]
            .into_iter()
            .map(cmd)
            .collect();
        let names: Vec<_> = filter_commands(&cmds, "con")
            .into_iter()
            .map(|i| cmds[i].name.as_str())
            .collect();
        assert_eq!(names, vec!["config", "context", "reconnect"]);
        assert_eq!(filter_commands(&cmds, "").len(), 5);
        assert!(filter_commands(&cmds, "zzz").is_empty());
        assert_eq!(filter_commands(&cmds, "CO").len(), 5);
    }
}
