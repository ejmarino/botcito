//! "Options" and "About" dialog windows.

use crate::app::{self, AppState};
use crate::claude::credentials;
use crate::config::{
    AUTO_WAKE_CHOICES, ClaudeMode, Config, DRAG_FPS_CHOICES, FlightRange, IdleMode, MAX_BLINK_SECS,
    MAX_SCALE, MAX_SLEEP_MINUTES, MAX_STALKED_SPEED, MIN_BLINK_SECS, MIN_SCALE, MIN_SLEEP_MINUTES,
    MIN_STALKED_SPEED, Modifiers, ThemePref, Thruster,
};
use crate::i18n::{self, t, tf};

mod pet_section;
use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, Hsla, IntoElement, ParentElement,
    Render, SharedString, Styled, Window, div, img, prelude::*, px, rgb,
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

fn page(window: &mut Window, title: String, children: Vec<AnyElement>) -> impl IntoElement {
    window.set_window_title(&title);
    div()
        .id("page")
        .overflow_y_scroll()
        .size_full()
        .bg(page_bg())
        .font_family(FONT)
        .text_size(px(14.))
        .text_color(text_color())
        .p_5()
        .flex()
        .flex_col()
        .gap_1()
        .children(children)
}

/// Moves to the previous/next entry of `DRAG_FPS_CHOICES` (unlimited is last).
/// The next auto-wake choice (minutes, 0 = off) in `AUTO_WAKE_CHOICES`.
fn step_auto_wake(current: u32, delta: i32) -> u32 {
    let i = AUTO_WAKE_CHOICES
        .iter()
        .position(|&m| m == current)
        .unwrap_or(0) as i32;
    let i = (i + delta).clamp(0, AUTO_WAKE_CHOICES.len() as i32 - 1);
    AUTO_WAKE_CHOICES[i as usize]
}

fn step_fps(current: u32, delta: i32) -> u32 {
    let i = DRAG_FPS_CHOICES
        .iter()
        .position(|&f| f == current)
        .unwrap_or(0) as i32;
    let i = (i + delta).clamp(0, DRAG_FPS_CHOICES.len() as i32 - 1);
    DRAG_FPS_CHOICES[i as usize]
}

pub struct OptionsView {
    /// The saved API key, masked; `None` when there is none.
    masked_key: Option<String>,
    /// Personality, "what to remember" and memory of each pet.
    pets: pet_section::PetSection,
    /// Result of the last key action: (text, is error).
    notice: Option<(String, bool)>,
}

/// Anthropic's page on third-party use of plan logins (linked from Options).
const TERMS_URL: &str = "https://code.claude.com/docs/en/legal-and-compliance";

impl OptionsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut v = Self {
            masked_key: None,
            notice: None,
            pets: pet_section::PetSection::new(window, cx),
        };
        v.refresh_key();
        v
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
        out.push(
            div()
                .pt_4()
                .pb_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t("options.claude.title"))
                .into_any_element(),
        );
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
        let state = cx.global::<AppState>();
        let cfg = state.config.clone();
        let pet_name = state.pet.display_name.clone();
        let folder = match &cfg.pet_dir {
            Some(d) => d.display().to_string(),
            None => t("options.bundled"),
        };
        let error = state.pet_error.clone();
        let recipe_warnings = state.pet.recipes.warnings.clone();

        let mut children: Vec<AnyElement> = Vec::new();

        // Pet
        children.push(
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
                        .child(t("options.pet"))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(pet_name)),
                )
                .child(div().text_size(px(12.)).text_color(muted()).child(format!(
                    "{}: {}",
                    t("options.pet_folder"),
                    folder
                )))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .pt_1()
                        .child(button(
                            "choose",
                            t("options.choose_folder"),
                            false,
                            |_, _, cx| app::choose_pet_folder(cx),
                        ))
                        .children(crate::pet::bundled_ids().map(|id| {
                            button(
                                SharedString::from(format!("bundled-{id}")),
                                tf(
                                    "options.use_bundled",
                                    &[("pet", &crate::pet::Pet::bundled_display_name(id))],
                                ),
                                cfg.pet_dir.is_none() && cfg.bundled_pet == id,
                                move |_, _, cx| app::set_bundled_pet(cx, id),
                            )
                        }))
                        .child(button(
                            "reload",
                            t("options.reload_pet"),
                            false,
                            |_, _, cx| app::reload_pet(cx),
                        )),
                )
                .when(!recipe_warnings.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .pt_1()
                            .text_size(px(12.))
                            .text_color(danger())
                            .child(tf(
                                "options.recipe_warnings",
                                &[("n", &recipe_warnings.len().to_string())],
                            ))
                            .children(recipe_warnings.iter().map(|w| format!("• {w}"))),
                    )
                })
                .children(error.map(|e| {
                    div()
                        .text_size(px(12.))
                        .text_color(danger())
                        .child(tf("options.pet_error", &[("error", &e)]))
                }))
                .into_any_element(),
        );

        // Claude (payment mode, key, program)
        let claude = self.claude_section(&cfg, cx);
        children.extend(claude);

        // Personality, what to remember and memory, per pet
        let pets = self.pets.render(cx, |v: &mut OptionsView| &mut v.pets);
        children.extend(pets);
        children.push(div().pt_3().into_any_element());

        // Size
        children.push(
            row(
                t("options.size"),
                stepper(
                    "scale",
                    format!("{:.0}%", cfg.scale * 100.),
                    |cx| {
                        app::update_config(cx, |c| {
                            c.scale = ((c.scale - 0.1) * 10.).round() / 10.;
                            c.scale = c.scale.clamp(MIN_SCALE, MAX_SCALE);
                        })
                    },
                    |cx| {
                        app::update_config(cx, |c| {
                            c.scale = ((c.scale + 0.1) * 10.).round() / 10.;
                            c.scale = c.scale.clamp(MIN_SCALE, MAX_SCALE);
                        })
                    },
                ),
            )
            .into_any_element(),
        );

        // Sleep timeout
        let minutes = cfg.sleep_after_secs / 60;
        children.push(
            row(
                t("options.sleep_after"),
                stepper(
                    "sleep",
                    tf("options.minutes", &[("n", &minutes.to_string())]),
                    |cx| {
                        app::update_config(cx, |c| {
                            let m = (c.sleep_after_secs / 60).saturating_sub(1);
                            c.sleep_after_secs = m.clamp(MIN_SLEEP_MINUTES, MAX_SLEEP_MINUTES) * 60;
                        })
                    },
                    |cx| {
                        app::update_config(cx, |c| {
                            let m = c.sleep_after_secs / 60 + 1;
                            c.sleep_after_secs = m.clamp(MIN_SLEEP_MINUTES, MAX_SLEEP_MINUTES) * 60;
                        })
                    },
                ),
            )
            .into_any_element(),
        );

        // Waking up on its own
        let wake_label = if cfg.auto_wake_minutes == 0 {
            t("options.off_short")
        } else {
            tf(
                "options.minutes",
                &[("n", &cfg.auto_wake_minutes.to_string())],
            )
        };
        children.push(
            row(
                t("options.auto_wake"),
                stepper(
                    "autowake",
                    wake_label,
                    |cx| {
                        app::update_config(cx, |c| {
                            c.auto_wake_minutes = step_auto_wake(c.auto_wake_minutes, -1)
                        })
                    },
                    |cx| {
                        app::update_config(cx, |c| {
                            c.auto_wake_minutes = step_auto_wake(c.auto_wake_minutes, 1)
                        })
                    },
                ),
            )
            .into_any_element(),
        );

        // Following the mouse with the look poses (codex-pet v2 pets)
        let mut gaze_label = div().flex().flex_col().child(
            div()
                .text_color(text_color())
                .child(t("options.gaze_follow")),
        );
        if !cx.global::<AppState>().pet.has_look() {
            gaze_label = gaze_label.child(
                div()
                    .text_xs()
                    .text_color(muted())
                    .child(t("options.gaze_needs_v2")),
            );
        }
        children.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .py_2()
                .border_b_1()
                .border_color(divider())
                .child(gaze_label)
                .child(toggle("gaze", cfg.gaze_follow, |c, v| c.gaze_follow = v))
                .into_any_element(),
        );

        // Blink frequency
        children.push(
            row(
                t("options.blink_every"),
                stepper(
                    "blink",
                    tf(
                        "options.seconds",
                        &[("n", &cfg.blink_every_secs.to_string())],
                    ),
                    |cx| {
                        app::update_config(cx, |c| {
                            c.blink_every_secs = c
                                .blink_every_secs
                                .saturating_sub(1)
                                .clamp(MIN_BLINK_SECS, MAX_BLINK_SECS)
                        })
                    },
                    |cx| {
                        app::update_config(cx, |c| {
                            c.blink_every_secs =
                                (c.blink_every_secs + 1).clamp(MIN_BLINK_SECS, MAX_BLINK_SECS)
                        })
                    },
                ),
            )
            .into_any_element(),
        );

        // Drag animation speed limit
        let fps_label = if cfg.drag_max_fps == 0 {
            t("options.unlimited")
        } else {
            tf("options.fps", &[("n", &cfg.drag_max_fps.to_string())])
        };
        children.push(
            row(
                t("options.drag_max_fps"),
                stepper(
                    "dragfps",
                    fps_label,
                    |cx| app::update_config(cx, |c| c.drag_max_fps = step_fps(c.drag_max_fps, -1)),
                    |cx| app::update_config(cx, |c| c.drag_max_fps = step_fps(c.drag_max_fps, 1)),
                ),
            )
            .into_any_element(),
        );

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

        // Idle mode
        let mode_button = |id: &'static str, label: String, mode: IdleMode| {
            button(id, label, cfg.idle_mode == mode, move |_, _, cx| {
                app::update_config(cx, |c| c.idle_mode = mode)
            })
        };
        children.push(
            row(
                t("options.idle_mode"),
                div()
                    .flex()
                    .gap_1()
                    .child(mode_button(
                        "idle-still",
                        t("options.idle_still"),
                        IdleMode::Still,
                    ))
                    .child(mode_button(
                        "idle-floating",
                        t("options.idle_floating"),
                        IdleMode::Floating,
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
                t("options.shadow"),
                toggle("shadow", cfg.shadow, |c, v| c.shadow = v),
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
        children.push(
            div()
                .flex()
                .justify_end()
                .pt_2()
                .child(button("close", t("options.close"), true, |_, window, _| {
                    window.remove_window()
                }))
                .into_any_element(),
        );

        page(window, t("options.title"), children)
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
        page(window, t("about.title"), children)
    }
}
