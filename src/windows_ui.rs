//! "Options" and "About" dialog windows.

use crate::app::{self, AppState};
use crate::config::{Config, MAX_SCALE, MAX_SLEEP_MINUTES, MIN_SCALE, MIN_SLEEP_MINUTES};
use crate::i18n::{self, t, tf};
use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, Hsla, IntoElement, ParentElement,
    Render, SharedString, Styled, Window, div, img, prelude::*, px, rgb,
};

const FONT: &str = "Segoe UI";

fn text_color() -> Hsla {
    rgb(0x1f2328).into()
}
fn muted() -> Hsla {
    rgb(0x656d76).into()
}
fn accent() -> Hsla {
    rgb(0xf07a1a).into()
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
        (gpui::white(), text_color(), rgb(0xd0d7de).into())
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
        .border_color(rgb(0xeaeef2))
        .child(div().text_color(text_color()).child(label))
        .child(control)
}

fn toggle(id: &'static str, value: bool, set: fn(&mut Config, bool)) -> impl IntoElement {
    div()
        .flex()
        .gap_1()
        .child(button(
            (id, 1usize),
            t("options.on"),
            value,
            move |_, _, cx| app::update_config(cx, |c| set(c, true)),
        ))
        .child(button(
            (id, 0usize),
            t("options.off"),
            !value,
            move |_, _, cx| app::update_config(cx, |c| set(c, false)),
        ))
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
        .size_full()
        .bg(rgb(0xf6f8fa))
        .font_family(FONT)
        .text_size(px(14.))
        .text_color(text_color())
        .p_5()
        .flex()
        .flex_col()
        .gap_1()
        .children(children)
}

pub struct OptionsView;

impl Render for OptionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = cx.global::<AppState>();
        let cfg = state.config.clone();
        let pet_name = state.pet.display_name.clone();
        let folder = match &cfg.pet_dir {
            Some(d) => d.display().to_string(),
            None => t("options.bundled"),
        };
        let error = state.pet_error.clone();

        let mut children: Vec<AnyElement> = Vec::new();

        // Pet
        children.push(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .py_2()
                .border_b_1()
                .border_color(rgb(0xeaeef2))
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
                        .child(button(
                            "bundled",
                            t("options.use_default"),
                            cfg.pet_dir.is_none(),
                            |_, _, cx| app::set_pet_dir(cx, None),
                        )),
                )
                .children(error.map(|e| {
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(0xcf222e))
                        .child(tf("options.pet_error", &[("error", &e)]))
                }))
                .into_any_element(),
        );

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
                .bg(gpui::white())
                .border_1()
                .border_color(rgb(0xd0d7de))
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
