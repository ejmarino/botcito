//! The "Assistants" tab of Options: the list, importing a zip, the assistants
//! folder, the animations of the chosen assistant, and the settings shared by
//! all. See `openspec/changes/assistants-tab`.

use super::{
    OptionsView, accent, border, button, danger, group, locked, muted, note, row, section,
    step_auto_wake, step_fps, stepper, surface, toggle,
};
use crate::app::{self, AppState};
use crate::assistant_import::{self, ImportError, Prepared};
use crate::assistants::{self, Entry, Origin};
use crate::config::{
    Config, IdleMode, MAX_BLINK_SECS, MAX_SCALE, MAX_SLEEP_MINUTES, MIN_BLINK_SECS, MIN_SCALE,
    MIN_SLEEP_MINUTES,
};
use crate::i18n::{Message, t, tf};
use crate::prefs::Setting;
use crate::recipe_copy;
use crate::recipes::Which;
use gpui::{
    AnyElement, App, ClickEvent, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent,
    ParentElement, ScrollHandle, Styled, Window, div, prelude::*, px,
};
use std::path::PathBuf;

/// A line about the last action: (text, is error).
type Notice = Option<(Message, bool)>;

/// What the tab remembers while Options is open.
pub struct AssistantsTab {
    /// The list is open, with this entry under the keyboard.
    open: Option<usize>,
    list_scroll: ScrollHandle,
    pub focus: FocusHandle,
    notice: Notice,
    /// A checked zip that waits for permission to replace a folder.
    replacing: Option<(Prepared, PathBuf)>,
    /// A zip is being checked or written.
    importing: bool,
    confirm_restore: bool,
    animations_notice: Notice,
}

/// The entry that the arrows go to from `from`: the next one that can be
/// chosen, or the same one at the end of the list.
fn step(entries: &[Entry], from: usize, down: bool) -> usize {
    let ok = |i: &usize| entries[*i].problem.is_none();
    let next = if down {
        (from + 1..entries.len()).find(ok)
    } else {
        (0..from.min(entries.len())).rev().find(ok)
    };
    next.unwrap_or(from)
}

fn origin_text(origin: Origin) -> String {
    t(match origin {
        Origin::Bundled => "assistants.origin_bundled",
        Origin::UserFolder => "assistants.origin_user",
        Origin::Elsewhere => "assistants.origin_elsewhere",
    })
}

fn notice_line(notice: &Notice) -> Option<AnyElement> {
    notice.as_ref().map(|(message, error)| {
        note(message.text())
            .text_color(if *error { danger() } else { accent() })
            .into_any_element()
    })
}

impl AssistantsTab {
    pub fn new(cx: &mut Context<OptionsView>) -> Self {
        Self {
            open: None,
            list_scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            notice: None,
            replacing: None,
            importing: false,
            confirm_restore: false,
            animations_notice: None,
        }
    }

    /// Another assistant is on the screen.
    pub fn assistant_changed(&mut self) {
        self.confirm_restore = false;
        self.animations_notice = None;
    }
}

impl OptionsView {
    pub(super) fn assistants_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut choice = self.list_rows(cx);
        choice.extend(self.folder_rows(cx));
        let animations = self.animation_rows(cx);
        let (texts, memory) = self.pets.render(cx, |v: &mut OptionsView| &mut v.pets);
        vec![
            group(t("assistants.group_assistant")),
            section(t("assistants.choice"), choice),
            section(t("animations.title"), animations),
            section(t("shared.title"), shared_rows(cx)),
            group(t("assistants.group_ai")),
            section(t("assistants.character"), texts),
            section(t("options.memory.title"), memory),
        ]
    }

    // ---- The list ----

    pub(super) fn open_list(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<AppState>();
        let chosen = assistants::chosen_dir(&state.config);
        let at = state.assistants.iter().position(|e| e.dir == chosen);
        self.assistants.open = Some(at.unwrap_or(0));
        app::refresh_assistants(cx);
        cx.notify();
    }

    fn choose(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        if entry.problem.is_some() {
            return;
        }
        self.assistants.open = None;
        self.assistants.notice = None;
        let (origin, dir, name) = (entry.origin, entry.dir.clone(), entry.name.clone());
        // Outside this update: choosing also updates this window.
        cx.defer(move |cx| app::choose_assistant(cx, origin, &dir, &name));
        cx.notify();
    }

    fn list_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let Some(at) = self.assistants.open else {
            if ["enter", "space", "down", "up"].contains(&key) {
                self.open_list(cx);
                cx.stop_propagation();
            }
            return;
        };
        let entries = &cx.global::<AppState>().assistants;
        let to = match key {
            "down" => step(entries, at, true),
            "up" => step(entries, at, false),
            "enter" | "space" => {
                if let Some(entry) = entries.get(at).cloned() {
                    self.choose(&entry, cx);
                }
                cx.stop_propagation();
                return;
            }
            "escape" => {
                self.assistants.open = None;
                at
            }
            _ => return,
        };
        if self.assistants.open.is_some() {
            self.assistants.open = Some(to);
            self.assistants.list_scroll.scroll_to_item(to);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn list_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = cx.global::<AppState>();
        let entries = state.assistants.clone();
        let chosen = assistants::chosen_dir(&state.config);
        let pet = state.pet.clone();
        let stand_in = state.stand_in.clone();
        let load_error = state.pet_error.clone();
        let current = entries.iter().find(|e| e.dir == chosen);
        let is_open = self.assistants.open.is_some();

        let header = div()
            .id("assistant-list-button")
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(border())
            .bg(surface())
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                window.focus(&this.assistants.focus.clone(), cx);
                if this.assistants.open.take().is_none() {
                    this.open_list(cx);
                }
                cx.notify();
            }))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(pet.display_name.clone()),
            )
            .children(
                current
                    .filter(|_| stand_in.is_none())
                    .map(|e| note(origin_text(e.origin))),
            )
            .child(
                div()
                    .text_color(muted())
                    .child(if is_open { "▴" } else { "▾" }),
            );
        let mut list = div()
            .id("assistant-list")
            .track_focus(&self.assistants.focus)
            .on_key_down(cx.listener(Self::list_key))
            .flex()
            .flex_col()
            .gap_1()
            .pb_2()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(t("assistants.assistant"))
                    .child(header),
            );
        if is_open {
            let rows = entries.iter().enumerate().map(|(i, e)| {
                let twins = entries.iter().filter(|o| o.data_id == e.data_id).count() > 1;
                let mut place = origin_text(e.origin);
                if twins || e.origin == Origin::Elsewhere {
                    place = format!("{place} · {}", e.folder_name());
                }
                let reason = e.problem.as_ref().map(|p| p.message().text());
                let entry = e.clone();
                let under_keys = self.assistants.open == Some(i);
                div()
                    .id(("assistant", i))
                    .flex()
                    .flex_col()
                    .px_3()
                    .py_1()
                    .rounded_sm()
                    .when(under_keys, |d| d.bg(super::divider()))
                    .when(reason.is_some(), |d| d.opacity(0.55))
                    .when(reason.is_none(), |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(super::divider()))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.choose(&entry, cx)
                            }))
                    })
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .gap_4()
                            .child(
                                div()
                                    .when(e.dir == chosen, |d| {
                                        d.font_weight(FontWeight::SEMIBOLD).text_color(accent())
                                    })
                                    .child(e.name.clone()),
                            )
                            .child(note(place)),
                    )
                    .children(reason.map(note))
            });
            list = list.child(
                div()
                    .id("assistant-list-items")
                    .track_scroll(&self.assistants.list_scroll)
                    .overflow_y_scroll()
                    .max_h(px(260.))
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(border())
                    .bg(surface())
                    .children(rows),
            );
        }

        let mut out = vec![list.into_any_element()];
        if let Some(s) = stand_in {
            let text = tf(
                "assistants.stand_in",
                &[
                    ("pet", &pet.display_name),
                    ("folder", &s.missing.display().to_string()),
                ],
            );
            out.push(note(text).text_color(danger()).into_any_element());
            if s.missing.is_dir() {
                let why = s.why.message().text();
                out.push(note(why).text_color(danger()).into_any_element());
            }
        }
        if let Some((name, why)) = load_error {
            let text = Message::new("assistants.load_error")
                .arg("name", name)
                .nested("error", why.message())
                .text();
            out.push(note(text).text_color(danger()).into_any_element());
        }
        let data_id = pet.data_id();
        if entries.iter().filter(|e| e.data_id == data_id).count() > 1 {
            let text = tf("assistants.shared_data", &[("id", &data_id)]);
            out.push(note(text).into_any_element());
        }
        out.extend(notice_line(&self.assistants.notice));
        out.extend(self.replace_question(cx));
        let import = button(
            "import",
            t("assistants.import"),
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| this.ask_for_zip(cx)),
        );
        let reload = button("reload", t("assistants.reload"), false, |_, _, cx| {
            app::reload_assistant(cx)
        });
        out.push(
            div()
                .flex()
                .gap_2()
                .pt_1()
                .pb_2()
                .child(if self.assistants.importing {
                    locked(import).into_any_element()
                } else {
                    import.into_any_element()
                })
                .child(reload)
                .into_any_element(),
        );
        out
    }

    // ---- Importing a zip ----

    fn ask_for_zip(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("assistants.import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(zip) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.import(zip, cx));
            }
        })
        .detach();
    }

    /// Checks a zip, and installs it unless it has to replace something.
    pub(super) fn import(&mut self, zip: PathBuf, cx: &mut Context<Self>) {
        let user_dir = assistants::user_dir(&cx.global::<AppState>().config);
        self.assistants.notice = None;
        self.assistants.replacing = None;
        self.assistants.importing = true;
        cx.notify();
        let checked = cx.background_executor().spawn(async move {
            let prepared = assistant_import::prepare(&zip)?;
            let old = prepared.conflict(&user_dir);
            Ok((prepared, old))
        });
        cx.spawn(async move |this, cx| {
            let checked = checked.await;
            let _ = this.update(cx, |this, cx| {
                this.assistants.importing = false;
                match checked {
                    Ok((prepared, None)) => this.install(prepared, false, cx),
                    Ok((prepared, Some(old))) => this.assistants.replacing = Some((prepared, old)),
                    Err(e) => this.import_failed(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn import_failed(&mut self, e: ImportError) {
        let message = Message::new("assistants.import_error").nested("error", e.message());
        self.assistants.notice = Some((message, true));
    }

    fn install(&mut self, prepared: Prepared, replace: bool, cx: &mut Context<Self>) {
        let user_dir = assistants::user_dir(&cx.global::<AppState>().config);
        self.assistants.importing = true;
        let name = prepared.name.clone();
        let installed = cx
            .background_executor()
            .spawn(async move { assistant_import::install(&prepared, &user_dir, replace) });
        cx.spawn(async move |this, cx| {
            let installed = installed.await;
            let _ = this.update(cx, |this, cx| {
                this.assistants.importing = false;
                match installed {
                    Ok(dir) => {
                        let message = Message::new("assistants.imported")
                            .arg("name", &name)
                            .arg("folder", dir.display());
                        this.assistants.notice = Some((message, false));
                        cx.defer(move |cx| {
                            app::choose_assistant(cx, Origin::UserFolder, &dir, &name);
                            app::refresh_assistants(cx);
                        });
                    }
                    Err(e) => this.import_failed(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn replace_question(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (prepared, old) = self.assistants.replacing.as_ref()?;
        let question = tf(
            "assistants.replace_question",
            &[
                ("folder", &assistants::folder_name(old)),
                ("name", &prepared.name),
                ("backups", assistant_import::BACKUPS_DIR),
            ],
        );
        Some(confirm(
            question,
            ("replace-no", t("assistants.cancel")),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.assistants.replacing = None;
                cx.notify();
            }),
            ("replace-yes", t("assistants.replace")),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some((prepared, _)) = this.assistants.replacing.take() {
                    this.install(prepared, true, cx);
                }
                cx.notify();
            }),
        ))
    }

    // ---- The assistants folder ----

    fn folder_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = cx.global::<AppState>();
        let dir = assistants::user_dir(&state.config);
        let custom = state.config.assistants_dir.is_some();
        let empty = !state
            .assistants
            .iter()
            .any(|e| e.origin == Origin::UserFolder);
        let mut buttons = div().flex().gap_1().flex_none().child(button(
            "folder-choose",
            t("assistants.folder_choose"),
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| this.ask_for_folder(cx)),
        ));
        if custom {
            buttons = buttons.child(button(
                "folder-default",
                t("assistants.folder_default"),
                false,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.assistants.notice = None;
                    app::set_assistants_dir(cx, None);
                }),
            ));
        }
        let text = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(t("assistants.folder"))
            .child(note(dir.display().to_string()))
            .when(empty, |d| d.child(note(t("assistants.folder_empty"))));
        vec![
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .py_2()
                .border_t_1()
                .border_color(super::divider())
                .child(text)
                .child(buttons)
                .into_any_element(),
        ]
    }

    fn ask_for_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("assistants.folder").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let ok = app::set_assistants_dir(cx, paths.into_iter().next());
                let one = || (Message::new("assistants.folder_is_one"), true);
                this.assistants.notice = (!ok).then(one);
                cx.notify();
            });
        })
        .detach();
    }

    // ---- Animations ----

    /// Opens a file or a folder, and says it in the tab if that fails.
    pub(super) fn open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.assistants.animations_notice = None;
        cx.spawn(async move |this, cx| {
            if let Err(e) = crate::platform::open_path(path).await {
                let _ = this.update(cx, |this, cx| {
                    let message = Message::new("animations.open_error").arg("error", e);
                    this.assistants.animations_notice = Some((message, true));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn write_failed(&mut self, e: std::io::Error) {
        let message = Message::new("animations.write_error").arg("error", e);
        self.assistants.animations_notice = Some((message, true));
    }

    pub(super) fn edit_animations(&mut self, open: bool, cx: &mut Context<Self>) {
        let pet = cx.global::<AppState>().pet.clone();
        self.assistants.confirm_restore = false;
        match recipe_copy::ensure(&pet.data(), &pet) {
            Ok(path) if open => self.open_path(path, cx),
            Ok(_) => {}
            Err(e) => self.write_failed(e),
        }
        cx.notify();
    }

    fn open_data_folder(&mut self, cx: &mut Context<Self>) {
        let dir = cx.global::<AppState>().pet.data().dir().to_path_buf();
        match std::fs::create_dir_all(&dir) {
            Ok(()) => self.open_path(dir, cx),
            Err(e) => self.write_failed(e),
        }
        cx.notify();
    }

    fn restore_animations(&mut self, cx: &mut Context<Self>) {
        self.assistants.confirm_restore = false;
        match recipe_copy::restore(&cx.global::<AppState>().pet.data()) {
            Ok(()) => {
                let message = Message::new("animations.restored");
                self.assistants.animations_notice = Some((message, false));
                cx.defer(|cx| {
                    app::refresh_recipes(cx);
                });
            }
            Err(e) => self.write_failed(e),
        }
        cx.notify();
    }

    fn animation_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pet = cx.global::<AppState>().pet.clone();
        let data = pet.data();
        let state = recipe_copy::state(&data, &pet);
        let path = data.dir().join(crate::recipes::FILE);
        let restore = button(
            "animations-restore",
            t("animations.restore"),
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.assistants.confirm_restore = true;
                this.assistants.animations_notice = None;
                cx.notify();
            }),
        );
        let has_file = state != recipe_copy::State::None;
        let buttons = div()
            .flex()
            .gap_2()
            .pt_1()
            .child(button(
                "animations-edit",
                t("animations.edit"),
                false,
                cx.listener(|this, _: &ClickEvent, _, cx| this.edit_animations(true, cx)),
            ))
            .child(button(
                "animations-folder",
                t("animations.open_folder"),
                false,
                cx.listener(|this, _: &ClickEvent, _, cx| this.open_data_folder(cx)),
            ))
            .child(if has_file {
                restore.into_any_element()
            } else {
                locked(restore).into_any_element()
            });
        let mut out = vec![
            note(tf("animations.help", &[("pet", &pet.display_name)])).into_any_element(),
            buttons.into_any_element(),
            note(path.display().to_string()).into_any_element(),
        ];
        if self.assistants.confirm_restore && has_file {
            out.push(confirm(
                t("animations.restore_question"),
                ("animations-restore-no", t("assistants.cancel")),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.assistants.confirm_restore = false;
                    cx.notify();
                }),
                ("animations-restore-yes", t("animations.restore_yes")),
                cx.listener(|this, _: &ClickEvent, _, cx| this.restore_animations(cx)),
            ));
        }
        out.extend(notice_line(&self.assistants.animations_notice));
        let changed = recipe_copy::State::Edited {
            original_changed: true,
        };
        if state == changed {
            out.push(note(t("animations.original_changed")).into_any_element());
        }
        if has_file && pet.own_recipes_broken() {
            out.push(note(t("animations.own_broken")).into_any_element());
        }
        let problems = &pet.recipes.warnings;
        if !problems.is_empty() {
            let n = problems.len().to_string();
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pt_1()
                    .text_size(px(12.))
                    .text_color(danger())
                    .child(tf("animations.problems", &[("n", &n)]))
                    .children(problems.iter().map(|p| format!("• {}", p.text())))
                    .into_any_element(),
            );
        }
        out
    }
}

/// A question with its two buttons.
fn confirm(
    question: String,
    (no_id, no): (&'static str, String),
    on_no: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    (yes_id, yes): (&'static str, String),
    on_yes: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .py_2()
        .text_size(px(12.5))
        .child(div().min_w_0().text_color(danger()).child(question))
        .child(
            div()
                .flex()
                .gap_1()
                .flex_none()
                .child(button(no_id, no, false, on_no))
                .child(button(yes_id, yes, true, on_yes)),
        )
        .into_any_element()
}

/// The settings for every assistant. One that comes from the files of the
/// current assistant shows the value in use, and can't be changed here.
fn shared_rows(cx: &App) -> Vec<AnyElement> {
    let state = cx.global::<AppState>();
    let own = &state.pet.recipes.settings;
    let cfg = state.prefs();
    let mut out = vec![note(t("shared.help")).into_any_element()];
    let mut add = |setting: Setting, control: AnyElement| {
        let label = setting.label().text();
        let why = match own.source(setting) {
            // Following the mouse needs the look poses of codex-pet v2.
            _ if setting == Setting::FollowMouse && !state.pet.has_look() => {
                "options.gaze_needs_v2"
            }
            Some(Which::User) => "shared.from_user_file",
            Some(Which::Assistant) => "shared.from_assistant_file",
            None => return out.push(row(label, control).into_any_element()),
        };
        out.push(locked_row(label, t(why), control));
    };

    let set_scale = |delta: f32| {
        move |cx: &mut App| {
            app::update_config(cx, |c| {
                let scale = ((c.scale + delta) * 10.).round() / 10.;
                c.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
            })
        }
    };
    add(
        Setting::Size,
        stepper(
            "scale",
            format!("{:.0}%", cfg.scale * 100.),
            set_scale(-0.1),
            set_scale(0.1),
        )
        .into_any_element(),
    );

    let minutes = |n: u64| tf("options.minutes", &[("n", &n.to_string())]);
    let set_sleep = |delta: i64| {
        move |cx: &mut App| {
            app::update_config(cx, |c| {
                let m = (c.sleep_after_secs / 60).saturating_add_signed(delta);
                c.sleep_after_secs = m.clamp(MIN_SLEEP_MINUTES, MAX_SLEEP_MINUTES) * 60;
            })
        }
    };
    add(
        Setting::SleepAfter,
        stepper(
            "sleep",
            minutes(cfg.sleep_after_secs / 60),
            set_sleep(-1),
            set_sleep(1),
        )
        .into_any_element(),
    );

    let wake = match cfg.auto_wake_minutes {
        0 => t("options.off_short"),
        m => minutes(m.into()),
    };
    let set_wake = |delta: i32| {
        move |cx: &mut App| {
            app::update_config(cx, |c| {
                c.auto_wake_minutes = step_auto_wake(c.auto_wake_minutes, delta)
            })
        }
    };
    add(
        Setting::AutoWake,
        stepper("autowake", wake, set_wake(-1), set_wake(1)).into_any_element(),
    );

    let gaze = cfg.gaze_follow && state.pet.has_look();
    add(
        Setting::FollowMouse,
        toggle("gaze", gaze, |c, v| c.gaze_follow = v).into_any_element(),
    );

    let set_blink = |delta: i64| {
        move |cx: &mut App| {
            app::update_config(cx, |c| {
                let s = c.blink_every_secs.saturating_add_signed(delta);
                c.blink_every_secs = s.clamp(MIN_BLINK_SECS, MAX_BLINK_SECS);
            })
        }
    };
    add(
        Setting::BlinkEvery,
        stepper(
            "blink",
            tf(
                "options.seconds",
                &[("n", &cfg.blink_every_secs.to_string())],
            ),
            set_blink(-1),
            set_blink(1),
        )
        .into_any_element(),
    );

    let mode_button = |id: &'static str, label: String, mode: IdleMode| {
        button(id, label, cfg.idle_mode == mode, move |_, _, cx| {
            app::update_config(cx, |c| c.idle_mode = mode)
        })
    };
    add(
        Setting::IdleMode,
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
            ))
            .into_any_element(),
    );

    let fps = match cfg.drag_max_fps {
        0 => t("options.unlimited"),
        n => tf("options.fps", &[("n", &n.to_string())]),
    };
    let set_fps = |delta: i32| {
        move |cx: &mut App| {
            app::update_config(cx, |c| c.drag_max_fps = step_fps(c.drag_max_fps, delta))
        }
    };
    add(
        Setting::DragMaxFps,
        stepper("dragfps", fps, set_fps(-1), set_fps(1)).into_any_element(),
    );

    let shadow: fn(&mut Config, bool) = |c, v| c.shadow = v;
    add(
        Setting::Shadow,
        toggle("shadow", cfg.shadow, shadow).into_any_element(),
    );
    out
}

/// A setting that can't be changed now, with the reason under its name.
fn locked_row(label: String, why: String, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_2()
        .border_b_1()
        .border_color(super::divider())
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(label)
                .child(note(why)),
        )
        .child(locked(control))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::PetError;

    #[test]
    fn the_arrows_skip_the_ones_that_cannot_be_chosen() {
        let entry = |ok: bool| Entry {
            origin: Origin::UserFolder,
            dir: PathBuf::new(),
            data_id: String::new(),
            name: String::new(),
            problem: (!ok).then_some(PetError::NotAPicture),
        };
        let list = [true, false, false, true, false].map(entry);
        assert_eq!(step(&list, 0, true), 3);
        assert_eq!(step(&list, 3, true), 3);
        assert_eq!(step(&list, 3, false), 0);
        assert_eq!(step(&list, 0, false), 0);
        assert_eq!(step(&[], 0, true), 0);
        assert_eq!(step(&[], 7, false), 7);
    }
}
