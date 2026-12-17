//! "Options" and "About" dialog windows.

use crate::app::{self, AppState};
use crate::claude::credentials;
use crate::config::{
    AUTO_WAKE_CHOICES, ClaudeMode, Config, DRAG_FPS_CHOICES, FlightRange, MAX_STALKED_SPEED,
    MIN_STALKED_SPEED, Modifiers, ThemePref, Thruster,
};
use crate::i18n::{self, t, tf};

mod assistants_tab;
mod pet_section;
use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, Hsla, IntoElement, ParentElement,
    Render, ScrollHandle, SharedString, Styled, Subscription, Window, div, img, prelude::*, px,
    rgb,
};

const FONT: &str = "Segoe UI";

/// Light or dark variant, following [`crate::appearance`].
fn c(light: u32, dark: u32) -> Hsla {
    rgb(crate::appearance::pick(light, dark)).into()
}
fn text_color() -> Hsla {
    c(0x1f2328, 0xe6edf3)
}
fn muted() -> Hsla {
    c(0x656d76, 0x9198a1)
}
fn accent() -> Hsla {
    rgb(0xf07a1a).into()
}
fn page_bg() -> Hsla {
    c(0xf6f8fa, 0x0d1117)
}
fn surface() -> Hsla {
    c(0xffffff, 0x161b22)
}
fn border() -> Hsla {
    c(0xd0d7de, 0x30363d)
}
fn divider() -> Hsla {
    c(0xeaeef2, 0x21262d)
}
fn toggle_off() -> Hsla {
    c(0xc4ccd4, 0x484f58)
}
fn danger() -> Hsla {
    c(0xcf222e, 0xf85149)
}

fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, fg, border) = if selected {
        (accent(), gpui::white(), accent())
    } else {
        (surface(), text_color(), border())
    };
    div()
        .id(id.into())
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .on_click(on_click)
        .child(label.into())
}

fn row(label: String, control: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .py_2()
        .border_b_1()
        .border_color(divider())
        .child(div().text_color(text_color()).child(label))
        .child(control)
}

/// The title of a group of settings.
fn heading(text: String) -> AnyElement {
    div()
        .pt_4()
        .pb_1()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
        .into_any_element()
}

/// A small line of explanation.
fn note(text: String) -> gpui::Div {
    div().text_size(px(12.)).text_color(muted()).child(text)
}

/// A control that can be seen but not used.
fn locked(control: impl IntoElement) -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        .child(div().opacity(0.45).child(control))
        .child(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .cursor(gpui::CursorStyle::OperationNotAllowed),
        )
}

/// The row that picks the modifier keys of a mode, and a line under it when
/// some key is dimmed because it would give the `other` mode's combination.
fn keys_rows(
    label: String,
    id: &'static str,
    keys: Modifiers,
    other: Modifiers,
    field: fn(&mut Config) -> &mut Modifiers,
) -> Vec<AnyElement> {
    type Flip = fn(&mut Modifiers);
    let all: [(&'static str, bool, Flip); 4] = [
        ("Ctrl", keys.ctrl, |m| m.ctrl = !m.ctrl),
        ("Alt", keys.alt, |m| m.alt = !m.alt),
        ("Shift", keys.shift, |m| m.shift = !m.shift),
        ("Win", keys.meta, |m| m.meta = !m.meta),
    ];
    let mut any_taken = false;
    let mut buttons = div().flex().items_center().gap_1();
    for (i, (name, on, flip)) in all.into_iter().enumerate() {
        let mut new = keys;
        flip(&mut new);
        let taken = Modifiers::taken(new, other);
        any_taken |= taken;
        buttons = buttons.child(div().when(taken, |d| d.opacity(0.35)).child(button(
            (id, i),
            name,
            on,
            move |_, _, cx| {
                if !taken {
                    app::update_config(cx, |c| flip(field(c)));
                }
            },
        )));
    }
    if keys.is_empty() {
        buttons = buttons.child(
            div()
                .pl_1()
                .text_size(px(12.))
                .text_color(muted())
                .child(t("options.disabled")),
        );
    }
    let mut out = vec![row(label, buttons).into_any_element()];
    if any_taken {
        out.push(
            div()
                .pt_1()
                .text_size(px(12.))
                .text_color(muted())
                .child(t("options.keys_taken"))
                .into_any_element(),
        );
    }
    out
}

/// On/off switch: a pill with a sliding knob.
fn toggle(id: &'static str, value: bool, set: fn(&mut Config, bool)) -> impl IntoElement {
    let (track, knob_offset) = if value {
        (accent(), px(20.))
    } else {
        (toggle_off(), px(2.))
    };
    div()
        .id(id)
        .relative()
        .w(px(42.))
        .h(px(24.))
        .rounded_full()
        .bg(track)
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .on_click(move |_, _, cx| app::update_config(cx, |c| set(c, !value)))
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(knob_offset)
                .size(px(20.))
                .rounded_full()
                .bg(gpui::white())
                .shadow_sm(),
        )
}

fn stepper(
    id: &'static str,
    value: String,
    dec: impl Fn(&mut App) + 'static,
    inc: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(button((id, 0usize), "-", false, move |_, _, cx| dec(cx)))
        .child(div().min_w(px(64.)).flex().justify_center().child(value))
        .child(button((id, 1usize), "+", false, move |_, _, cx| inc(cx)))
}

fn page(window: &mut Window, title: String) -> gpui::Div {
    window.set_window_title(&title);
    div()
        .size_full()
        .bg(page_bg())
        .font_family(FONT)
        .text_size(px(14.))
        .text_color(text_color())
        .flex()
        .flex_col()
}

/// The next auto-wake choice (minutes, 0 = off) in `AUTO_WAKE_CHOICES`.
fn step_auto_wake(current: u32, delta: i32) -> u32 {
    let i = AUTO_WAKE_CHOICES
        .iter()
        .position(|&m| m == current)
        .unwrap_or(0) as i32;
    let i = (i + delta).clamp(0, AUTO_WAKE_CHOICES.len() as i32 - 1);
    AUTO_WAKE_CHOICES[i as usize]
}

/// Moves to the previous/next entry of `DRAG_FPS_CHOICES` (unlimited is last).
fn step_fps(current: u32, delta: i32) -> u32 {
    let i = DRAG_FPS_CHOICES
        .iter()
        .position(|&f| f == current)
        .unwrap_or(0) as i32;
    let i = (i + delta).clamp(0, DRAG_FPS_CHOICES.len() as i32 - 1);
    DRAG_FPS_CHOICES[i as usize]
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    General,
    Assistants,
}

pub struct OptionsView {
    /// Where each tab is scrolled to.
    scroll: [ScrollHandle; 2],
    assistants: assistants_tab::AssistantsTab,
    _subs: Vec<Subscription>,
    /// The saved API key, masked; `None` when there is none.
    masked_key: Option<String>,
    /// Personality, "what to remember" and memory of the current assistant.
    pets: pet_section::PetSection,
    /// Result of the last key action: (text, is error).
    notice: Option<(String, bool)>,
}

/// Anthropic's page on third-party use of plan logins (linked from Options).
const TERMS_URL: &str = "https://code.claude.com/docs/en/legal-and-compliance";

impl OptionsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subs = vec![
            cx.observe_global_in::<AppState>(window, |this, window, cx| {
                if this.pets.follow_assistant(window, cx) {
                    this.assistants.assistant_changed();
                    cx.notify();
                }
            }),
        ];
        app::refresh_assistants(cx);
        let mut v = Self {
            scroll: Default::default(),
            assistants: assistants_tab::AssistantsTab::new(cx),
            _subs: subs,
            masked_key: None,
            notice: None,
            pets: pet_section::PetSection::new(window, cx),
        };
        v.refresh_key();
        #[cfg(debug_assertions)]
        v.run_script(window, cx);
        v
    }

    /// Debug builds: for screenshots and tests without a mouse.
    /// `BOTCITO_OPTIONS` has steps separated by commas: `assistants` (that
    /// tab), `list` (open it), `edit` (make the animations copy, without an
    /// editor) and `scroll=500`. `BOTCITO_IMPORT` is a zip to import.
    #[cfg(debug_assertions)]
    fn run_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for step in std::env::var("BOTCITO_OPTIONS")
            .unwrap_or_default()
            .split(',')
        {
            match step.split_once('=').unwrap_or((step, "")) {
                ("assistants", _) => self.show_tab(Tab::Assistants, window, cx),
                ("list", _) => self.open_list(cx),
                ("edit", _) => self.edit_animations(false, cx),
                ("scroll", y) => {
                    let y = y.parse().unwrap_or(0.);
                    let scroll = self.scroll[cx.global::<AppState>().options_tab as usize].clone();
                    cx.spawn(async move |this, cx| {
                        let pause = std::time::Duration::from_millis(800);
                        cx.background_executor().timer(pause).await;
                        scroll.set_offset(gpui::point(px(0.), px(-y)));
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                }
                _ => {}
            }
        }
        if let Some(zip) = std::env::var_os("BOTCITO_IMPORT") {
            self.import(zip.into(), cx);
        }
    }

    fn show_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        cx.global_mut::<AppState>().options_tab = tab;
        if tab == Tab::Assistants {
            // So the list can be used with the keyboard.
            window.focus(&self.assistants.focus.clone(), cx);
            app::refresh_assistants(cx);
        }
        cx.notify();
    }

    /// Reads the saved key once, to show it masked (never in full).
    fn refresh_key(&mut self) {
        self.masked_key = credentials::read(credentials::TARGET).map(|k| credentials::masked(&k));
    }

    fn set_mode(&mut self, mode: ClaudeMode, cx: &mut Context<Self>) {
        app::update_config(cx, |c| c.claude.mode = mode);
        crate::claude::setup::clear_cache();
        self.notice = None;
        cx.notify();
    }

    /// Saves the key on the clipboard. The key is never shown or typed into
    /// a visible field.
    fn paste_key(&mut self, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        self.notice = Some(if !credentials::plausible(&text) {
            (t("options.claude.key_not_on_clipboard"), true)
        } else {
            match credentials::write(credentials::TARGET, &text) {
                Ok(()) => {
                    crate::claude::setup::clear_cache();
                    self.refresh_key();
                    (t("options.claude.key_saved"), false)
                }
                Err(e) => (
                    tf("options.claude.key_error", &[("error", &e.message())]),
                    true,
                ),
            }
        });
        cx.notify();
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        self.notice = Some(match credentials::delete(credentials::TARGET) {
            Ok(()) => {
                crate::claude::setup::clear_cache();
                self.refresh_key();
                (t("options.claude.key_removed"), false)
            }
            Err(e) => (
                tf("options.claude.key_error", &[("error", &e.message())]),
                true,
            ),
        });
        cx.notify();
    }

    fn choose_cli(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("options.claude.choose_cli").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |_, cx| {
                app::update_config(cx, |c| c.claude.path = Some(path));
                crate::claude::setup::clear_cache();
                cx.notify();
            });
        })
        .detach();
    }

    /// The "Claude" part of Options: payment mode, key, CLI path.
    fn claude_section(&mut self, cfg: &Config, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(heading(t("options.claude.title")));
        let mode = cfg.claude.mode;
        out.push(
            row(
                t("options.claude.mode"),
                div()
                    .flex()
                    .gap_1()
                    .child(button(
                        "mode-plan",
                        t("options.claude.mode_plan"),
                        mode == ClaudeMode::Plan,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.set_mode(ClaudeMode::Plan, cx)
                        }),
                    ))
                    .child(button(
                        "mode-key",
                        t("options.claude.mode_api_key"),
                        mode == ClaudeMode::ApiKey,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.set_mode(ClaudeMode::ApiKey, cx)
                        }),
                    )),
            )
            .into_any_element(),
        );
        match mode {
            ClaudeMode::Plan => {
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_2()
                        .border_b_1()
                        .border_color(divider())
                        .text_size(px(12.))
                        .text_color(muted())
                        .child(t("options.claude.plan_notice"))
                        .child(div().flex().child(button(
                            "terms",
                            t("options.claude.terms_link"),
                            false,
                            |_, _, cx| cx.open_url(TERMS_URL),
                        )))
                        .into_any_element(),
                );
            }
            ClaudeMode::ApiKey => {
                let saved = self.masked_key.clone();
                let mut controls = div().flex().items_center().gap_2().child(
                    div()
                        .font_family("Cascadia Mono")
                        .text_size(px(12.))
                        .text_color(if saved.is_some() {
                            text_color()
                        } else {
                            muted()
                        })
                        .child(saved.clone().unwrap_or_else(|| t("options.claude.no_key"))),
                );
                controls = controls.child(button(
                    "key-paste",
                    if saved.is_some() {
                        t("options.claude.replace_key")
                    } else {
                        t("options.claude.paste_key")
                    },
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.paste_key(cx)),
                ));
                if saved.is_some() {
                    controls = controls.child(button(
                        "key-remove",
                        t("options.claude.remove_key"),
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.remove_key(cx)),
                    ));
                }
                out.push(row(t("options.claude.key"), controls).into_any_element());
                out.push(
                    div()
                        .py_1()
                        .text_size(px(12.))
                        .text_color(muted())
                        .child(t("options.claude.key_help"))
                        .into_any_element(),
                );
            }
        }
        if let Some((text, error)) = &self.notice {
            out.push(
                div()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(if *error { danger() } else { accent() })
                    .child(text.clone())
                    .into_any_element(),
            );
        }
        let path = cfg
            .claude
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| t("options.claude.cli_auto"));
        out.push(
            row(
                t("options.claude.cli"),
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .max_w(px(220.))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(12.))
                            .text_color(muted())
                            .child(path),
                    )
                    .child(button(
                        "cli-choose",
                        t("options.claude.choose_cli_button"),
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.choose_cli(cx)),
                    ))
                    .children(cfg.claude.path.is_some().then(|| {
                        button(
                            "cli-auto",
                            t("options.claude.cli_auto_button"),
                            false,
                            |_, _, cx| {
                                app::update_config(cx, |c| c.claude.path = None);
                                crate::claude::setup::clear_cache();
                            },
                        )
                    })),
            )
            .into_any_element(),
        );
        out
    }
}

impl Render for OptionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::apply(window, cx);
        let tab = cx.global::<AppState>().options_tab;
        let tab_button = |id: &'static str, label: &str, to: Tab| {
            button(
                id,
                t(label),
                tab == to,
                cx.listener(move |this, _: &ClickEvent, window, cx| this.show_tab(to, window, cx)),
            )
        };
        let tabs = div()
            .flex()
            .flex_none()
            .gap_1()
            .px_5()
            .pt_4()
            .pb_3()
            .border_b_1()
            .border_color(border())
            .child(tab_button(
                "tab-general",
                "options.tab_general",
                Tab::General,
            ))
            .child(tab_button(
                "tab-assistants",
                "options.tab_assistants",
                Tab::Assistants,
            ));
        let rows = match tab {
            Tab::General => self.general_tab(cx),
            Tab::Assistants => self.assistants_tab(cx),
        };
        let close = button("close", t("options.close"), true, |_, window, _| {
            window.remove_window()
        });
        page(window, t("options.title")).child(tabs).child(
            div()
                .id(("tab", tab as usize))
                .track_scroll(&self.scroll[tab as usize])
                .overflow_y_scroll()
                .flex_1()
                .min_h_0()
                .px_5()
                .pb_5()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows)
                        .child(div().flex().justify_end().pt_3().child(close)),
                ),
        )
    }
}

impl OptionsView {
    /// What is not about the assistants.
    fn general_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cfg = cx.global::<AppState>().config.clone();

        // Claude (payment mode, key, program)
        let mut children = self.claude_section(&cfg, cx);
        children.push(div().pt_3().into_any_element());

        // Slingshot: modifier keys (multi-select) and what happens after landing.
        children.extend(keys_rows(
            t("options.slingshot_keys"),
            "key",
            cfg.slingshot_keys,
            cfg.catch_keys,
            |c| &mut c.slingshot_keys,
        ));
        let home = cfg.slingshot_return_home;
        children.push(
            row(
                t("options.slingshot_after"),
                div()
                    .flex()
                    .gap_1()
                    .child(button(
                        "sl-home",
                        t("options.return_home"),
                        home,
                        |_, _, cx| app::update_config(cx, |c| c.slingshot_return_home = true),
                    ))
                    .child(button("sl-stay", t("options.stay"), !home, |_, _, cx| {
                        app::update_config(cx, |c| c.slingshot_return_home = false)
                    })),
            )
            .into_any_element(),
        );

        let range_button = |id: &'static str, label: String, range: FlightRange| {
            button(id, label, cfg.slingshot_range == range, move |_, _, cx| {
                app::update_config(cx, |c| c.slingshot_range = range)
            })
        };
        children.push(
            row(
                t("options.slingshot_range"),
                div()
                    .flex()
                    .gap_1()
                    .child(range_button(
                        "range-all",
                        t("options.range_all"),
                        FlightRange::All,
                    ))
                    .child(range_button(
                        "range-monitor",
                        t("options.range_monitor"),
                        FlightRange::Monitor,
                    )),
            )
            .into_any_element(),
        );

        children.push(
            row(
                t("options.slingshot_trajectory"),
                toggle("trajectory", cfg.slingshot_trajectory, |c, v| {
                    c.slingshot_trajectory = v
                }),
            )
            .into_any_element(),
        );

        // "Catch me if you can"
        children.extend(keys_rows(
            t("options.catch_keys"),
            "catch-key",
            cfg.catch_keys,
            cfg.slingshot_keys,
            |c| &mut c.catch_keys,
        ));
        children.push(
            row(
                t("options.stalked_speed"),
                stepper(
                    "stalked-speed",
                    format!("{}%", cfg.stalked_speed),
                    |cx| {
                        app::update_config(cx, |c| {
                            c.stalked_speed = c
                                .stalked_speed
                                .saturating_sub(25)
                                .clamp(MIN_STALKED_SPEED, MAX_STALKED_SPEED)
                        })
                    },
                    |cx| {
                        app::update_config(cx, |c| {
                            c.stalked_speed =
                                (c.stalked_speed + 25).clamp(MIN_STALKED_SPEED, MAX_STALKED_SPEED)
                        })
                    },
                ),
            )
            .into_any_element(),
        );
        let effect_button = |id: &'static str, label: String, effect: Thruster| {
            button(
                id,
                label,
                cfg.catch_propulsion == effect,
                move |_, _, cx| app::update_config(cx, |c| c.catch_propulsion = effect),
            )
        };
        children.push(
            row(
                t("options.stalked_effect"),
                div()
                    .flex()
                    .gap_1()
                    .child(effect_button(
                        "fx-gas",
                        t("options.effect_gas"),
                        Thruster::Gas,
                    ))
                    .child(effect_button(
                        "fx-fire",
                        t("options.effect_fire"),
                        Thruster::Fire,
                    ))
                    .child(effect_button(
                        "fx-bubbles",
                        t("options.effect_bubbles"),
                        Thruster::Bubbles,
                    )),
            )
            .into_any_element(),
        );

        children.push(
            row(
                t("options.always_on_top"),
                toggle("topmost", cfg.always_on_top, |c, v| c.always_on_top = v),
            )
            .into_any_element(),
        );
        children.push(
            row(
                t("options.autostart"),
                toggle("autostart", cfg.start_with_windows, |c, v| {
                    c.start_with_windows = v
                }),
            )
            .into_any_element(),
        );

        // Theme
        let theme_button = |id: &'static str, label: String, theme: ThemePref| {
            button(id, label, cfg.theme == theme, move |_, _, cx| {
                app::update_config(cx, |c| c.theme = theme)
            })
        };
        children.push(
            row(
                t("options.theme"),
                div()
                    .flex()
                    .gap_1()
                    .child(theme_button(
                        "theme-system",
                        t("options.theme_system"),
                        ThemePref::System,
                    ))
                    .child(theme_button(
                        "theme-light",
                        t("options.theme_light"),
                        ThemePref::Light,
                    ))
                    .child(theme_button(
                        "theme-dark",
                        t("options.theme_dark"),
                        ThemePref::Dark,
                    )),
            )
            .into_any_element(),
        );

        // Language
        let mut langs = div().flex().gap_1();
        langs = langs.child(button(
            "lang-auto",
            t("options.language_auto"),
            cfg.language == i18n::AUTO,
            |_, _, cx| app::update_config(cx, |c| c.language = i18n::AUTO.into()),
        ));
        for (code, name) in i18n::available() {
            langs = langs.child(button(
                SharedString::from(format!("lang-{code}")),
                name,
                cfg.language == code,
                move |_, _, cx| app::update_config(cx, |c| c.language = code.into()),
            ));
        }
        children.push(row(t("options.language"), langs).into_any_element());

        children.push(
            div()
                .pt_3()
                .text_size(px(11.))
                .text_color(muted())
                .child(tf(
                    "options.saved_to",
                    &[("path", &Config::path().display().to_string())],
                ))
                .into_any_element(),
        );
        children
    }
}

pub struct AboutView;

impl Render for AboutView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::apply(window, cx);
        let pet = cx.global::<AppState>().pet.clone();
        let frame = pet.frame(0, 0).image.clone();
        let children: Vec<AnyElement> = vec![
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(img(frame).w(px(96.)).h(px(104.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(24.))
                                .font_weight(FontWeight::BOLD)
                                .child("Botcito"),
                        )
                        .child(div().text_color(muted()).child(tf(
                            "about.version",
                            &[("version", env!("CARGO_PKG_VERSION"))],
                        ))),
                )
                .into_any_element(),
            div()
                .py_2()
                .text_color(muted())
                .child(t("about.tagline"))
                .into_any_element(),
            div()
                .mt_2()
                .p_3()
                .rounded_md()
                .bg(surface())
                .border_1()
                .border_color(border())
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(muted())
                        .child(t("about.pet")),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} ({})", pet.display_name, pet.id)),
                )
                .child(div().child(pet.description.clone()))
                .into_any_element(),
            div()
                .flex()
                .justify_end()
                .pt_3()
                .child(button("close", t("about.close"), true, |_, window, _| {
                    window.remove_window()
                }))
                .into_any_element(),
        ];
        page(window, t("about.title"))
            .p_5()
            .gap_1()
            .children(children)
    }
}
