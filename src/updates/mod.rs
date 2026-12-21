//! Updates from the releases of ejmarino/botcito on GitHub: checking at
//! startup and once a day, downloading, verifying and running the installer.
//! See `openspec/changes/updates/design.md`.

pub mod check;
pub mod download;
pub mod http;
pub mod install;
pub mod net;
pub mod source;
pub mod state;

/// The same versions as the build, with their order.
#[path = "../../xtask/src/version.rs"]
#[allow(dead_code)]
pub mod version;

use crate::app::{self, AppState};
use check::Outcome;
use download::DownloadError;
use gpui::App;
use source::{Channel, Details, Source};
use state::State;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use version::Version;

/// The version of this program.
pub fn running() -> Version {
    Version::parse(env!("BOTCITO_VERSION")).unwrap_or_else(|| Version::parse("0.0.0").unwrap())
}

/// The downloaded installer, before it is run.
#[derive(Debug, Clone)]
pub enum Download {
    None,
    Running { details: Details, done: u64 },
    Ready { details: Details, path: PathBuf },
}

/// What is asked before Botcito closes to update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Claude is answering or a card waits for the user.
    Busy,
    /// The chat is open and idle.
    Open,
}

/// Why downloading or installing did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Download(DownloadError),
    /// The installer could not be started.
    Start(String),
}

pub struct Updates {
    /// `None`: a debug build without a test source; nothing is checked.
    pub source: Option<Source>,
    pub checking: bool,
    /// The last result and when (seconds since 1970).
    pub last: Option<(Outcome, u64)>,
    /// When the last check started, also from earlier runs.
    pub last_check: Option<u64>,
    pub download: Download,
    pub ask: Option<Ask>,
    pub problem: Option<Problem>,
    /// The update to this version, started in an earlier run, did not finish.
    pub unfinished: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl Updates {
    pub fn new() -> Self {
        Updates {
            source: Source::from_env(),
            checking: false,
            last: None,
            last_check: None,
            download: Download::None,
            ask: None,
            problem: None,
            unfinished: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The version the tray tells about, if any.
    pub fn told(&self, skipped: Option<&str>) -> Option<Details> {
        self.last
            .as_ref()
            .and_then(|(o, _)| check::tells(o, skipped))
    }
}

impl Default for Updates {
    fn default() -> Self {
        Self::new()
    }
}

/// The builds followed now.
pub fn channel(cx: &App) -> Channel {
    check::channel(cx.global::<AppState>().config.updates.follow, &running())
}

/// At startup: cleans what an earlier run left, and schedules the checks.
pub fn init(cx: &mut App) {
    let dir = state::dir();
    let mut saved = State::load(&dir);
    download::remove_partials(&dir);
    match install::pending(
        saved.pending.as_deref(),
        saved.pending_from.as_deref(),
        &running(),
    ) {
        install::Pending::None => {}
        install::Pending::Done => {
            download::remove_installers(&dir);
            saved.pending = None;
            saved.pending_from = None;
            saved.save(&dir);
        }
        install::Pending::Failed(version) => {
            cx.global_mut::<AppState>().updates.unfinished = Some(version);
            saved.pending = None;
            saved.pending_from = None;
            saved.save(&dir);
        }
    }
    cx.global_mut::<AppState>().updates.last_check = saved.last_check;
    schedule(cx);
}

/// 20 seconds after start, and then every minute, checks when it is due
/// (design D3). Nothing waits for it.
fn schedule(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_secs(state::STARTUP_DELAY_SECS))
            .await;
        let mut at_startup = true;
        loop {
            cx.update(|cx| {
                let s = cx.global::<AppState>();
                let on = s.config.updates.check_at_startup && s.updates.source.is_some();
                if on && state::due(s.updates.last_check, state::now_secs(), at_startup) {
                    check_now(cx);
                }
            });
            at_startup = false;
            cx.background_executor()
                .timer(Duration::from_secs(60))
                .await;
        }
    })
    .detach();
}

/// Looks for a newer version now, in the background.
pub fn check_now(cx: &mut App) {
    let channel = channel(cx);
    let updates = &mut cx.global_mut::<AppState>().updates;
    let Some(source) = updates.source.clone() else {
        return;
    };
    if updates.checking {
        return;
    }
    updates.checking = true;
    let now = state::now_secs();
    updates.last_check = Some(now);
    let dir = state::dir();
    let mut saved = State::load(&dir);
    saved.last_check = Some(now);
    saved.save(&dir);
    refresh(cx);
    let task = cx.background_executor().spawn(async move {
        let cancel = AtomicBool::new(false);
        let release = source.details(Channel::Release, &cancel);
        let main = (channel == Channel::Main).then(|| source.details(Channel::Main, &cancel));
        check::decide(&running(), channel, release, main)
    });
    cx.spawn(async move |cx| {
        let outcome = task.await;
        if let Outcome::Failed(e) = &outcome {
            eprintln!("botcito: could not check for updates: {e:?}");
        }
        cx.update(|cx| {
            let updates = &mut cx.global_mut::<AppState>().updates;
            updates.checking = false;
            updates.last = Some((outcome, now));
            refresh(cx);
        });
    })
    .detach();
}

/// Downloads `details`' installer with progress, then installs it.
pub fn download_and_install(details: Details, cx: &mut App) {
    let updates = &mut cx.global_mut::<AppState>().updates;
    let Some(source) = updates.source.clone() else {
        return;
    };
    if matches!(updates.download, Download::Running { .. }) {
        return;
    }
    // Already downloaded and still the same file: straight to installing.
    if let Download::Ready { details: d, path } = &updates.download
        && *d == details
        && download::verified(path, d)
    {
        install_ready(cx);
        return;
    }
    updates.problem = None;
    updates.ask = None;
    updates.download = Download::Running {
        details: details.clone(),
        done: 0,
    };
    updates.cancel = Arc::new(AtomicBool::new(false));
    let cancel = updates.cancel.clone();
    refresh(cx);

    let done = Arc::new(AtomicU64::new(0));
    let finished = Arc::new(AtomicBool::new(false));
    let task = {
        let (done, finished, details) = (done.clone(), finished.clone(), details.clone());
        cx.background_executor().spawn(async move {
            let r = download::download(
                &source,
                &details,
                &state::dir(),
                &mut |n| done.store(n, Ordering::Relaxed),
                &cancel,
            );
            finished.store(true, Ordering::Relaxed);
            r
        })
    };
    cx.spawn(async move |cx| {
        // The bar moves while the file arrives.
        while !finished.load(Ordering::Relaxed) {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let n = done.load(Ordering::Relaxed);
            cx.update(|cx| {
                if let Download::Running { done, .. } =
                    &mut cx.global_mut::<AppState>().updates.download
                {
                    *done = n;
                }
                cx.refresh_windows();
            });
        }
        let result = task.await;
        cx.update(|cx| {
            let updates = &mut cx.global_mut::<AppState>().updates;
            match result {
                Ok(path) => {
                    updates.download = Download::Ready { details, path };
                    install_ready(cx);
                }
                Err(DownloadError::Fetch(http::FetchError::Canceled)) => {
                    updates.download = Download::None;
                }
                Err(e) => {
                    eprintln!("botcito: the update download failed: {e:?}");
                    updates.download = Download::None;
                    updates.problem = Some(Problem::Download(e));
                }
            }
            refresh(cx);
        });
    })
    .detach();
}

pub fn cancel_download(cx: &mut App) {
    cx.global::<AppState>()
        .updates
        .cancel
        .store(true, Ordering::Relaxed);
}

/// What to ask before closing, from the chat's state (design D5 step 4).
pub fn ask_for(chat_open: bool, chat_busy: bool) -> Option<Ask> {
    match (chat_open, chat_busy) {
        (false, _) => None,
        (true, true) => Some(Ask::Busy),
        (true, false) => Some(Ask::Open),
    }
}

/// The chat's state; debug builds can pretend one with
/// `BOTCITO_UPDATE_PRETEND_CHAT=open|busy`, for screenshots.
fn chat_state(cx: &App) -> (bool, bool) {
    #[cfg(debug_assertions)]
    match std::env::var("BOTCITO_UPDATE_PRETEND_CHAT").as_deref() {
        Ok("open") => return (true, false),
        Ok("busy") => return (true, true),
        _ => {}
    }
    let state = cx.global::<AppState>();
    (state.chat_window.is_some(), state.chat_busy)
}

/// Installs the downloaded file, asking first if the chat is there.
pub fn install_ready(cx: &mut App) {
    if !matches!(
        cx.global::<AppState>().updates.download,
        Download::Ready { .. }
    ) {
        return;
    }
    let (open, busy) = chat_state(cx);
    if let Some(ask) = ask_for(open, busy) {
        cx.global_mut::<AppState>().updates.ask = Some(ask);
        refresh(cx);
        app::open_options_at(crate::windows_ui::Tab::Updates, cx);
        return;
    }
    run_installer(cx);
}

/// The user said to update now.
pub fn confirm(cx: &mut App) {
    cx.global_mut::<AppState>().updates.ask = None;
    run_installer(cx);
}

/// The user said to wait: the file stays, and "Install" is offered.
pub fn wait(cx: &mut App) {
    cx.global_mut::<AppState>().updates.ask = None;
    refresh(cx);
}

/// Records the pending version, starts the installer and quits.
fn run_installer(cx: &mut App) {
    let Download::Ready { details, path } = cx.global::<AppState>().updates.download.clone() else {
        return;
    };
    if !download::verified(&path, &details) {
        let updates = &mut cx.global_mut::<AppState>().updates;
        updates.download = Download::None;
        updates.problem = Some(Problem::Download(DownloadError::Mismatch));
        let _ = std::fs::remove_file(&path);
        refresh(cx);
        return;
    }
    let dir = state::dir();
    let mut saved = State::load(&dir);
    saved.pending = Some(details.version.to_string());
    saved.pending_from = Some(running().to_string());
    saved.save(&dir);
    match install::start(&path, &dir.join("install.log")) {
        Ok(()) => app::quit_app(cx),
        Err(e) => {
            eprintln!("botcito: could not start the installer: {e}");
            saved.pending = None;
            saved.pending_from = None;
            saved.save(&dir);
            cx.global_mut::<AppState>().updates.problem = Some(Problem::Start(e.to_string()));
            refresh(cx);
        }
    }
}

/// The tray and the open windows show the new state.
fn refresh(cx: &mut App) {
    app::refresh_tray(cx);
    cx.refresh_windows();
}

/// Debug builds: downloads what the check offers (or "install anyway"),
/// as soon as a check has found it. For trial runs without a mouse.
#[cfg(debug_assertions)]
pub fn download_when_found(cx: &mut App) {
    cx.spawn(async move |cx| {
        for _ in 0..600 {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let found = cx.update(|cx| {
                cx.global::<AppState>()
                    .updates
                    .last
                    .as_ref()
                    .and_then(|(o, _)| match o {
                        Outcome::Offer(d) | Outcome::Ahead(d) => Some(d.clone()),
                        _ => None,
                    })
            });
            if let Some(d) = found {
                cx.update(|cx| download_and_install(d, cx));
                return;
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_before_closing_the_chat() {
        assert_eq!(ask_for(false, false), None);
        // A closed chat can't be busy, but a stale flag must not ask.
        assert_eq!(ask_for(false, true), None);
        assert_eq!(ask_for(true, false), Some(Ask::Open));
        assert_eq!(ask_for(true, true), Some(Ask::Busy));
    }
}
