//! The "Updates" section of Options (design D9).

use super::*;
use crate::config::Follow;
use crate::updates::check::{self, Outcome};
use crate::updates::download::DownloadError;
use crate::updates::http::FetchError;
use crate::updates::source::{Channel, Details, LookupError};
use crate::updates::{self, Ask, Download, Problem, state};

/// `hace 5 min`, from seconds since 1970.
fn ago(then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    let n = |v: u64| v.to_string();
    match secs {
        0..60 => t("updates.ago_now"),
        60..3600 => tf("updates.ago_minutes", &[("n", &n(secs / 60))]),
        3600..86_400 => tf("updates.ago_hours", &[("n", &n(secs / 3600))]),
        _ => tf("updates.ago_days", &[("n", &n(secs / 86_400))]),
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_000_000.)
}

/// What the last check found, in a line.
fn outcome_text(outcome: &Outcome) -> String {
    match outcome {
        Outcome::UpToDate | Outcome::Ahead(_) => t("updates.up_to_date"),
        Outcome::Offer(d) => tf(
            "updates.new_version",
            &[("version", &d.version.to_string()), ("date", &date(d))],
        ),
        Outcome::NothingPublished => t("updates.nothing_published"),
        Outcome::Failed(LookupError::Fetch(FetchError::Offline | FetchError::Timeout)) => {
            t("updates.failed_offline")
        }
        Outcome::Failed(LookupError::Fetch(_)) => t("updates.failed_github"),
        Outcome::Failed(LookupError::Unsigned) => t("updates.error_unsigned"),
        Outcome::Failed(LookupError::NotVerified(_)) => t("updates.error_not_verified"),
    }
}

/// A place whose signature failed while the other one answered.
fn note_text(place: Channel, e: &LookupError) -> String {
    match (place, e) {
        (Channel::Release, LookupError::Unsigned) => t("updates.note_release_unsigned"),
        (Channel::Main, LookupError::Unsigned) => t("updates.note_main_unsigned"),
        (Channel::Release, _) => t("updates.note_release_not_verified"),
        (Channel::Main, _) => t("updates.note_main_not_verified"),
    }
}

/// Whether the section should point at `updates.log`.
fn signature_trouble(u: &updates::Updates) -> bool {
    !u.notes.is_empty()
        || matches!(&u.last, Some((Outcome::Failed(e), _)) if e.is_signature())
        || matches!(&u.problem, Some(Problem::Download(DownloadError::Mismatch)))
}

fn date(d: &Details) -> String {
    match d.day() {
        Some((y, m, day)) => format!("{y}-{m:02}-{day:02}"),
        None => "?".into(),
    }
}

fn problem_text(problem: &Problem) -> String {
    match problem {
        Problem::Download(DownloadError::Mismatch) => t("updates.error_mismatch"),
        Problem::Download(DownloadError::Gone) => t("updates.error_gone"),
        Problem::Download(DownloadError::Fetch(_)) => t("updates.error_download"),
        Problem::Download(DownloadError::Disk(e)) => tf("updates.error_disk", &[("error", e)]),
        Problem::Start(e) => tf("updates.error_start", &[("error", e)]),
    }
}

fn open_in_explorer(path: std::path::PathBuf, cx: &mut App) {
    cx.spawn(async move |_| {
        if let Err(e) = crate::platform::open_path(path).await {
            eprintln!("botcito: could not open it: {e}");
        }
    })
    .detach();
}

/// A row of buttons.
fn actions(children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .py_2()
        .children(children)
        .into_any_element()
}

fn line(text: String) -> AnyElement {
    div().py_1().child(text).into_any_element()
}

fn warning(text: String) -> AnyElement {
    div()
        .py_1()
        .text_color(danger())
        .child(text)
        .into_any_element()
}

/// The bar of a download.
fn progress(done: u64, total: u64) -> AnyElement {
    let part = if total == 0 {
        0.
    } else {
        (done as f32 / total as f32).clamp(0., 1.)
    };
    div()
        .w_full()
        .h(px(8.))
        .my_1()
        .rounded_full()
        .bg(divider())
        .child(
            div()
                .h_full()
                .w(gpui::relative(part))
                .rounded_full()
                .bg(accent()),
        )
        .into_any_element()
}

impl OptionsView {
    pub(super) fn updates_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = cx.global::<AppState>();
        let cfg = state.config.updates.clone();
        let u = &state.updates;
        let running = updates::running();
        let now = state::now_secs();

        // This version
        let kind = if running.pre.is_empty() {
            "updates.kind_release"
        } else {
            "updates.kind_main"
        };
        let mut this = vec![
            row(
                t("updates.version"),
                div().child(tf(kind, &[("version", &running.to_string())])),
            )
            .into_any_element(),
        ];
        if u.source.is_none() {
            this.push(line(t("updates.dev_build")));
        } else {
            let status = match (&u.last, u.last_check) {
                // What was found is in its own box.
                (Some((Outcome::Offer(_), when)), _) => {
                    tf("updates.last_check", &[("when", &ago(*when, now))])
                }
                (Some((outcome, when)), _) => format!(
                    "{} {}",
                    tf("updates.last_check", &[("when", &ago(*when, now))]),
                    outcome_text(outcome)
                ),
                (None, Some(when)) => tf("updates.last_check", &[("when", &ago(when, now))]),
                (None, None) => t("updates.never_checked"),
            };
            let failed_signature =
                matches!(&u.last, Some((Outcome::Failed(e), _)) if e.is_signature());
            if failed_signature {
                this.push(warning(status));
            } else {
                this.push(line(status));
            }
            for (place, e) in &u.notes {
                this.push(warning(note_text(*place, e)));
            }
            let check = if u.checking {
                locked(button("check", t("updates.checking"), false, |_, _, _| {}))
                    .into_any_element()
            } else {
                button("check", t("updates.check_now"), true, |_, _, cx| {
                    updates::check_now(cx)
                })
                .into_any_element()
            };
            this.push(actions(vec![check]));
        }
        if signature_trouble(u) {
            let log = state::dir().join(updates::logfile::NAME);
            this.push(note(t("updates.see_log")).into_any_element());
            this.push(actions(vec![
                button(
                    "updates-log",
                    t("updates.show_log"),
                    false,
                    move |_, _, cx| open_in_explorer(log.clone(), cx),
                )
                .into_any_element(),
            ]));
        }
        if let Some(version) = &u.unfinished {
            this.push(warning(tf("updates.unfinished", &[("version", version)])));
            let log = state::dir().join("install.log");
            this.push(actions(vec![
                button("log", t("updates.show_log"), false, move |_, _, cx| {
                    open_in_explorer(log.clone(), cx)
                })
                .into_any_element(),
            ]));
        }

        // A new version, a download, a question
        let mut new: Vec<AnyElement> = Vec::new();
        let offered = u.last.as_ref().and_then(|(o, _)| match o {
            Outcome::Offer(d) => Some((d.clone(), false)),
            Outcome::Ahead(d) => Some((d.clone(), true)),
            _ => None,
        });
        match &u.download {
            Download::Running { details, done } => {
                new.push(line(tf(
                    "updates.downloading",
                    &[
                        ("version", &details.version.to_string()),
                        ("done", &megabytes(*done)),
                        ("total", &megabytes(details.size)),
                    ],
                )));
                new.push(progress(*done, details.size));
                new.push(actions(vec![
                    button("cancel", t("updates.cancel"), false, |_, _, cx| {
                        updates::cancel_download(cx)
                    })
                    .into_any_element(),
                ]));
            }
            Download::Ready { details, .. } => {
                let version = details.version.to_string();
                match u.ask {
                    Some(ask) => {
                        let (text, yes, no) = match ask {
                            Ask::Busy => {
                                ("updates.ask_busy", "updates.update_anyway", "updates.wait")
                            }
                            Ask::Open => {
                                ("updates.ask_open", "updates.update_now", "updates.not_now")
                            }
                        };
                        new.push(line(t(text)));
                        new.push(actions(vec![
                            button("yes", t(yes), true, |_, _, cx| updates::confirm(cx))
                                .into_any_element(),
                            button("no", t(no), false, |_, _, cx| updates::wait(cx))
                                .into_any_element(),
                        ]));
                    }
                    None => new.push(actions(vec![
                        button(
                            "install",
                            tf("updates.install", &[("version", &version)]),
                            true,
                            |_, _, cx| updates::install_ready(cx),
                        )
                        .into_any_element(),
                    ])),
                }
            }
            Download::None => {
                if let Some((d, ahead)) = offered {
                    let version = d.version.to_string();
                    let page = d.page();
                    if ahead {
                        new.push(line(tf("updates.ahead", &[("version", &version)])));
                    } else {
                        new.push(line(outcome_text(&Outcome::Offer(d.clone()))));
                        if d.channel == Channel::Main && d.commit.len() >= 7 {
                            new.push(
                                note(tf("updates.from_main", &[("commit", &d.commit[..7])]))
                                    .into_any_element(),
                            );
                        }
                        if check::tells(&Outcome::Offer(d.clone()), cfg.skipped.as_deref())
                            .is_none()
                        {
                            new.push(note(t("updates.skipped")).into_any_element());
                        }
                    }
                    let label = if ahead {
                        tf("updates.install_anyway", &[("version", &version)])
                    } else {
                        t("updates.download")
                    };
                    let mut buttons = vec![
                        button("download", label, !ahead, move |_, _, cx| {
                            updates::download_and_install(d.clone(), cx)
                        })
                        .into_any_element(),
                        button(
                            "page",
                            t("updates.view_on_github"),
                            false,
                            move |_, _, cx| cx.open_url(&page),
                        )
                        .into_any_element(),
                    ];
                    if !ahead && cfg.skipped.as_deref() != Some(version.as_str()) {
                        buttons.push(
                            button("skip", t("updates.skip"), false, move |_, _, cx| {
                                let v = version.clone();
                                app::update_config(cx, |c| c.updates.skipped = Some(v))
                            })
                            .into_any_element(),
                        );
                    }
                    new.push(actions(buttons));
                }
            }
        }
        if let Some(problem) = &u.problem {
            new.push(warning(problem_text(problem)));
            new.push(actions(vec![
                button("folder", t("updates.open_folder"), false, |_, _, cx| {
                    open_in_explorer(state::dir(), cx)
                })
                .into_any_element(),
            ]));
        }

        // What to look for
        let channel = check::channel(cfg.follow, &running);
        let follow = |id: &'static str, label: &str, to: Follow, on: bool| {
            button(id, t(label), on, move |_, _, cx| {
                app::update_config(cx, |c| c.updates.follow = to)
            })
        };
        let what = vec![
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .py_2()
                .child(follow(
                    "follow-releases",
                    "updates.follow_releases",
                    Follow::Releases,
                    channel == Channel::Release,
                ))
                .child(follow(
                    "follow-main",
                    "updates.follow_main",
                    Follow::Main,
                    channel == Channel::Main,
                ))
                .into_any_element(),
            row(
                t("updates.check_at_startup"),
                toggle("check-at-startup", cfg.check_at_startup, |c, v| {
                    c.updates.check_at_startup = v
                }),
            )
            .into_any_element(),
            note(t("updates.privacy")).py_2().into_any_element(),
        ];

        let mut out = vec![section(t("updates.this_version"), this)];
        if !new.is_empty() {
            out.push(section(t("updates.new_title"), new));
        }
        out.push(section(t("updates.what"), what));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_sizes() {
        crate::i18n::set_language("en");
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 3 * 86_400), "3 days ago");
        assert_eq!(megabytes(9_123_456), "9.1");
    }
}
