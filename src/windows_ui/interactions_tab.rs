//! The "Interactions" tab of Options: the active one, the keys, how far it may
//! go, and every plugin that was found with its settings. Nothing here knows any
//! plugin. See `openspec/changes/interaction-plugins`.

use super::{
    OptionsView, accent, border, button, danger, muted, note, row, section, stepper, switch,
};
use crate::app::{self, AppState};
use crate::config::{Config, FlightRange, Modifiers};
use crate::i18n::{Message, t, tf};
use crate::interactions::manifest::{Kind, Setting};
use crate::interactions::{self, Origin, Plugin, catalog};
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, div,
};
use serde_json::Value;

impl OptionsView {
    pub(super) fn interactions_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = cx.global::<AppState>();
        let cfg = &state.config;
        let mut usage = active_rows(cfg, &state.plugins);
        usage.extend(keys_rows(cfg.interaction_keys));
        usage.push(range_row(cfg.slingshot_range));
        let mut out = Vec::new();
        if state.plugins.is_empty() {
            let text = tf(
                "interactions.none",
                &[
                    ("bundled", &catalog::bundled_dir().display().to_string()),
                    ("user", &catalog::user_dir().display().to_string()),
                ],
            );
            out.push(note(text).into_any_element());
        }
        out.extend(
            state
                .plugins
                .iter()
                .enumerate()
                .map(|(i, p)| card(i, p, cfg)),
        );
        out.extend(self.plugin_folder_rows(cx));
        vec![
            section(t("interactions.usage"), usage),
            section(t("interactions.found"), out),
        ]
    }

    fn plugin_folder_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(t("interactions.folder"))
            .child(note(catalog::user_dir().display().to_string()));
        let open = button(
            "plugins-folder",
            t("interactions.open_folder"),
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| this.open_plugin_folder(cx)),
        );
        let mut out = vec![
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .pt_1()
                .pb_2()
                .child(text)
                .child(div().flex_none().child(open))
                .into_any_element(),
        ];
        if let Some(error) = &self.plugin_folder_error {
            let line = note(error.text()).text_color(danger());
            out.push(line.into_any_element());
        }
        out
    }

    /// Opens the user's folder of plugins, made now if there is none.
    fn open_plugin_folder(&mut self, cx: &mut Context<Self>) {
        self.plugin_folder_error = None;
        let dir = catalog::user_dir();
        let made = std::fs::create_dir_all(&dir).map_err(|e| e.to_string());
        cx.spawn(async move |this, cx| {
            let opened = match made {
                Ok(()) => crate::platform::open_path(dir).await,
                Err(e) => Err(e),
            };
            if let Err(e) = opened {
                let message = Message::new("interactions.folder_error").arg("error", e);
                let _ = this.update(cx, |this, cx| {
                    this.plugin_folder_error = Some(message);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }
}

/// The active interaction, and what is the matter if it can't start.
fn active_rows(cfg: &Config, plugins: &[Plugin]) -> Vec<AnyElement> {
    let id = &cfg.active_interaction;
    let active = catalog::find(plugins, id);
    let name = active.map_or_else(|| id.clone(), Plugin::name);
    let name = div().font_weight(FontWeight::SEMIBOLD).child(name);
    let problem = match active {
        None => Some(tf("interactions.active_missing", &[("id", id)])),
        Some(p) => p.ready().is_none().then(|| t("interactions.active_broken")),
    };
    let mut out = vec![row(t("interactions.active"), name).into_any_element()];
    out.extend(problem.map(|p| note(p).text_color(danger()).into_any_element()));
    out
}

/// The modifier keys, and some advice about the ones that Windows or other
/// programs use too.
fn keys_rows(keys: Modifiers) -> Vec<AnyElement> {
    type Flip = fn(&mut Modifiers);
    let all: [(&'static str, bool, Flip); 4] = [
        ("Ctrl", keys.ctrl, |m| m.ctrl = !m.ctrl),
        ("Alt", keys.alt, |m| m.alt = !m.alt),
        ("Shift", keys.shift, |m| m.shift = !m.shift),
        ("Win", keys.meta, |m| m.meta = !m.meta),
    ];
    let buttons = all.into_iter().enumerate().map(|(i, (name, on, flip))| {
        button(("key", i), name, on, move |_, _, cx| {
            app::update_config(cx, |c| flip(&mut c.interaction_keys))
        })
    });
    let buttons = div().flex().items_center().gap_1().children(buttons);
    let mut out = vec![
        row(t("interactions.keys"), buttons).into_any_element(),
        note(t("interactions.keys_help")).into_any_element(),
    ];
    for (on, key) in [
        (keys.is_empty(), "interactions.keys_off"),
        (keys.alt, "interactions.alt_advice"),
        (keys.meta, "interactions.win_advice"),
    ] {
        if on {
            out.push(note(t(key)).text_color(accent()).into_any_element());
        }
    }
    out
}

fn range_row(range: FlightRange) -> AnyElement {
    let choice = |id: &'static str, label: &str, to: FlightRange| {
        button(id, t(label), range == to, move |_, _, cx| {
            app::update_config(cx, |c| c.slingshot_range = to)
        })
    };
    let buttons = div()
        .flex()
        .gap_1()
        .child(choice("range-all", "options.range_all", FlightRange::All))
        .child(choice(
            "range-monitor",
            "options.range_monitor",
            FlightRange::Monitor,
        ));
    row(t("options.slingshot_range"), buttons).into_any_element()
}

/// A plugin: who made it, whether it can be used, and its settings.
fn card(i: usize, p: &Plugin, cfg: &Config) -> AnyElement {
    let origin = t(match p.origin {
        Origin::Bundled => "interactions.bundled",
        Origin::External => "interactions.external",
    });
    let about = match &p.manifest {
        Some(m) => tf(
            "interactions.about",
            &[
                ("origin", &origin),
                ("author", &m.author),
                ("version", &m.version),
            ],
        ),
        None => origin,
    };
    let title = div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(p.name()))
        .child(note(about));
    let is_active = p.id() == Some(&cfg.active_interaction) && p.problem().is_none();
    let action = p.ready().map(|(m, _)| {
        let id = m.id.clone();
        let label = t(if is_active {
            "interactions.in_use"
        } else {
            "interactions.use"
        });
        button(("use", i), label, is_active, move |_, _, cx| {
            interactions::choose(&id, cx)
        })
    });
    let mut card = div()
        .flex()
        .flex_col()
        .mb_2()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(if is_active { accent() } else { border() })
        .bg(super::page_bg())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(title)
                .children(action.map(|b| div().flex_none().child(b))),
        );
    if let Some(m) = &p.manifest
        && let Some(description) = &m.description
    {
        card = card.child(note(description.text()).pt_1().text_color(muted()));
    }
    if let Some(problem) = p.problem() {
        let text = Message::new("interactions.unusable").nested("why", problem.message());
        card = card.child(note(text.text()).pt_1().text_color(danger()));
        return card.into_any_element();
    }
    if let Some(why) = &p.failed {
        let text = Message::new("interactions.failed").nested("why", why.message());
        let dir = p.dir.clone();
        let retry = button(
            ("retry", i),
            t("interactions.retry"),
            false,
            move |_, _, cx| interactions::retry(&dir, cx),
        );
        card = card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .pt_1()
                .child(note(text.text()).min_w_0().text_color(danger()))
                .child(div().flex_none().child(retry)),
        );
    }
    if let Some(m) = &p.manifest {
        let saved = cfg.interaction_settings.get(&m.id);
        for (j, s) in m.settings.iter().enumerate() {
            let value = saved.and_then(|v| v.get(&s.key));
            card = card.child(setting_row(i * 100 + j, &m.id, s, value));
        }
    }
    card.into_any_element()
}

/// Saves the value of a setting of a plugin.
fn save(cx: &mut App, plugin: &str, key: &str, value: Value) {
    app::update_config(cx, |c| {
        let of = c.interaction_settings.entry(plugin.to_string());
        of.or_default().insert(key.to_string(), value);
    });
}

/// The control of a setting, by its type. `n` is different for each one.
fn setting_row(n: usize, plugin: &str, s: &Setting, saved: Option<&Value>) -> AnyElement {
    let now = s.value(saved);
    let (plugin, key) = (plugin.to_string(), s.key.clone());
    let set = move |cx: &mut App, value: Value| save(cx, &plugin, &key, value);
    let control = match &s.kind {
        Kind::Toggle { .. } => {
            let on = now.as_bool().unwrap_or(false);
            switch(("plugin-toggle", n), on, move |cx| set(cx, (!on).into())).into_any_element()
        }
        Kind::Choice { options, .. } => {
            let buttons = options.iter().enumerate().map(|(i, (value, name))| {
                let (set, value) = (set.clone(), value.clone());
                let selected = now.as_str() == Some(&value);
                let id = SharedString::from(format!("plugin-choice-{n}-{i}"));
                button(id, name.text(), selected, move |_, _, cx| {
                    set(cx, value.clone().into())
                })
            });
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap_1()
                .children(buttons)
                .into_any_element()
        }
        Kind::Number { .. } => {
            let (down, up) = (s.stepped(saved, false), s.stepped(saved, true));
            let more = set.clone();
            stepper(
                ("plugin-number", n),
                s.shown(&now),
                move |cx| set(cx, down.clone()),
                move |cx| more(cx, up.clone()),
            )
            .into_any_element()
        }
    };
    row(s.name.text(), control).into_any_element()
}
