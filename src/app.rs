//! Application-wide state: config, pet window, tray icon and dialog windows.

use crate::assistants::{self, Entry, Origin, StandIn};
use crate::config::Config;
use crate::i18n::{self, t, tf};
use crate::interactions::{self, Plugin};
use crate::monitors::{self, Layout, PetShape};
use crate::pet::{self, Pet, PetError};
use crate::pet_view::{PetView, window_size};
use crate::platform;
use crate::prefs::Prefs;
use crate::recipe_copy;
use crate::recipes;
use crate::windows_ui::{AboutView, OptionsView, Tab};
use futures::StreamExt;
use gpui::{
    App, AppContext, Bounds, Global, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct AppState {
    pub config: Config,
    pub pet_window: Option<WindowHandle<PetView>>,
    pub pet: Rc<Pet>,
    /// The assistant that could not be loaded when it was chosen, and why.
    pub pet_error: Option<(String, PetError)>,
    /// `pet` is the default one, because the chosen one can't be loaded.
    pub stand_in: Option<StandIn>,
    /// Every assistant found the last time Options looked.
    pub assistants: Vec<Entry>,
    /// Counts the looks, so that only the latest one is used.
    scans: u64,
    /// The tab that Options shows when it opens.
    pub options_tab: Tab,
    /// The chat window, while it exists (open or minimized).
    pub chat_window: Option<platform::Handle>,
    /// The monitors, as of the last settled change.
    pub layout: Layout,
    /// Counts the times the pet may have to move: monitor changes and
    /// "Bring the pet back". Whoever owns the pet compares it on every tick.
    pub layout_gen: u64,
    /// Counts the uses of "Bring the pet back".
    pub recall_gen: u64,
    /// Every interaction plugin found the last time, good or not.
    pub plugins: Vec<Plugin>,
    /// The animations of the plugins changed, and the recipes did not yet.
    pub recipes_outdated: bool,
    /// The list of interactions is open over the pet.
    pub list_open: bool,
    /// Claude is answering in the chat, or a card waits for the user.
    pub chat_busy: bool,
    /// Checking, downloading and installing updates.
    pub updates: crate::updates::Updates,
    options_window: Option<WindowHandle<OptionsView>>,
    about_window: Option<WindowHandle<AboutView>>,
    tray: Option<Tray>,
}

impl Global for AppState {}

impl AppState {
    /// The pet as the geometry sees it.
    pub fn pet_shape(&self) -> PetShape {
        PetShape {
            body: self.pet.body,
            size: self.prefs().scale,
        }
    }

    /// The settings in use for the assistant on the screen.
    pub fn prefs(&self) -> Prefs {
        self.prefs_of(&self.pet)
    }

    /// The ones in Options, with what the files of `pet` say on top.
    pub fn prefs_of(&self, pet: &Pet) -> Prefs {
        pet.recipes.settings.over(Prefs::from(&self.config))
    }
}

struct Tray {
    icon: TrayIcon,
    /// "Botcito <version>", not clickable.
    version: MenuItem,
    /// "Check for updates", or "Update to <version>…".
    updates: MenuItem,
    options: MenuItem,
    about: MenuItem,
    bring_back: MenuItem,
    quit: MenuItem,
}

pub fn run(cx: &mut App) {
    let config = Config::load();
    i18n::set_language(&config.language);
    // Prompt files of a run that did not end cleanly.
    crate::claude::prompt::clean_stale(&crate::claude::prompt::default_run_dir());

    // Before the assistant: its recipes include the animations of the plugins.
    let plugins = interactions::scan(&[]);
    for p in &plugins {
        if let Some(problem) = p.problem() {
            let why = problem.message().text();
            eprintln!(
                "botcito: the plugin in {} can't be used: {why}",
                p.dir.display()
            );
        }
    }
    recipes::set_plugin_actions(interactions::catalog::actions(&plugins));
    // If it fails, the choice stays in the settings.
    let (pet, stand_in) = assistants::load(&assistants::chosen_dir(&config), &default_dir());
    log_problems(&pet);
    // Keep the autostart entry pointing at the current executable.
    if config.start_with_windows {
        platform::set_autostart(true);
    }

    let mut layout = platform::monitors();
    if layout.0.is_empty() {
        layout = Layout::fallback();
    }
    cx.set_global(AppState {
        config,
        pet_window: None,
        pet: Rc::new(pet),
        pet_error: None,
        stand_in,
        assistants: Vec::new(),
        scans: 0,
        options_tab: Tab::default(),
        chat_window: None,
        layout,
        layout_gen: 0,
        recall_gen: 0,
        plugins,
        recipes_outdated: false,
        list_open: false,
        chat_busy: false,
        updates: crate::updates::Updates::new(),
        options_window: None,
        about_window: None,
        tray: None,
    });

    crate::chat::init(cx);
    open_pet_window(cx);
    create_tray(cx);
    crate::updates::init(cx);
    watch_monitors(cx);
    watch_recipes(cx);
}

/// The folder of the default assistant.
fn default_dir() -> PathBuf {
    pet::bundled_dir().join(pet::DEFAULT_BUNDLED)
}

fn log_problems(pet: &Pet) {
    for w in &pet.recipes.warnings {
        eprintln!("animation recipes: {}", w.text());
    }
}

/// Looks at the user's recipe file of the current pet once a second, and
/// applies it when it was saved.
fn watch_recipes(cx: &mut App) {
    let mut watch = recipe_copy::Watch::default();
    cx.spawn(async move |cx| {
        loop {
            let pause = std::time::Duration::from_secs(1);
            cx.background_executor().timer(pause).await;
            let dir = cx.update(|cx| cx.global::<AppState>().pet.data().dir().to_path_buf());
            let looked = dir.clone();
            let stamp = cx
                .background_executor()
                .spawn(async move { recipe_copy::stamp(&looked) })
                .await;
            let changed = watch.look(&dir, stamp);
            let outdated = cx.update(|cx| cx.global::<AppState>().recipes_outdated);
            if (changed || outdated) && cx.update(refresh_recipes) && changed {
                watch.applied();
            }
        }
    })
    .detach();
}

/// Reads the user's recipe file again. Returns false if the pet is busy and it
/// has to be tried later.
pub fn refresh_recipes(cx: &mut App) -> bool {
    let state = cx.global::<AppState>();
    let window = state.pet_window;
    let old = state.pet.clone();
    let busy = window.and_then(|h| h.update(cx, |v, _, _| v.busy()).ok());
    if busy == Some(true) {
        return false;
    }
    cx.global_mut::<AppState>().recipes_outdated = false;
    let pet = Rc::new(old.with_user_recipes());
    if pet.recipes != old.recipes {
        log_problems(&pet);
        let state = cx.global_mut::<AppState>();
        let before = state.prefs();
        state.pet = pet.clone();
        let same_prefs = state.prefs() == before;
        if let Some(h) = window {
            let _ = h.update(cx, |v, window, cx| {
                v.set_recipes(pet, cx);
                if !same_prefs {
                    v.apply_config(None, window, cx);
                }
            });
        }
    }
    cx.refresh_windows();
    true
}

/// Reads the monitors periodically. A settled change bumps `layout_gen`; the
/// pet window, the overlays and the chat react to it on their own ticks.
fn watch_monitors(cx: &mut App) {
    let mut settler = monitors::Settler::new(cx.global::<AppState>().layout.clone());
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(monitors::POLL).await;
            if let Some(layout) = settler.feed(platform::monitors()) {
                cx.update(|cx| {
                    let state = cx.global_mut::<AppState>();
                    state.layout = layout;
                    state.layout_gen += 1;
                });
            }
        }
    })
    .detach();
}

/// Takes the pet to the default place, whatever it is doing.
pub fn bring_back(cx: &mut App) {
    update_config(cx, |c| c.position = None);
    let state = cx.global_mut::<AppState>();
    state.recall_gen += 1;
    state.layout_gen += 1;
}

fn open_pet_window(cx: &mut App) {
    let state = cx.global::<AppState>();
    let pet = state.pet.clone();
    let sz = window_size(state.prefs().scale);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                sz,
            ))),
            titlebar: None,
            kind: WindowKind::PopUp,
            focus: false,
            show: true,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some("botcito".into()),
            ..Default::default()
        },
        move |window, cx| cx.new(|cx| PetView::new(pet, window, cx)),
    );
    cx.spawn(async move |cx| match task.await {
        Ok(handle) => cx.update(|cx| cx.global_mut::<AppState>().pet_window = Some(handle)),
        Err(e) => {
            eprintln!("botcito: could not open the pet window: {e:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn tray_icon_for(pet: &Pet) -> Option<Icon> {
    let (rgba, w, h) = pet.icon_rgba(32);
    Icon::from_rgba(rgba, w, h).ok()
}

/// The text of the updates entry of the tray.
fn updates_text(state: &AppState) -> String {
    match state.updates.told(state.config.updates.skipped.as_deref()) {
        Some(d) => tf("tray.update_to", &[("version", &d.version.to_string())]),
        None => t("tray.check_updates"),
    }
}

fn version_text() -> String {
    tf("tray.version", &[("version", env!("BOTCITO_VERSION"))])
}

fn create_tray(cx: &mut App) {
    let version = MenuItem::new(version_text(), false, None);
    let updates = MenuItem::new(updates_text(cx.global::<AppState>()), true, None);
    let options = MenuItem::new(t("tray.options"), true, None);
    let about = MenuItem::new(t("tray.about"), true, None);
    let bring_back_item = MenuItem::new(t("tray.bring_back"), true, None);
    let quit = MenuItem::new(t("tray.quit"), true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[
        &version,
        &updates,
        &PredefinedMenuItem::separator(),
        &options,
        &about,
        &PredefinedMenuItem::separator(),
        &bring_back_item,
        &quit,
    ]);

    let pet = cx.global::<AppState>().pet.clone();
    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(tf("app.tooltip", &[("pet", &pet.display_name)]));
    if let Some(icon) = tray_icon_for(&pet) {
        builder = builder.with_icon(icon);
    }
    let icon = match builder.build() {
        Ok(icon) => icon,
        Err(e) => {
            eprintln!("botcito: could not create the tray icon: {e}");
            return;
        }
    };

    let (tx, mut rx) = futures::channel::mpsc::unbounded::<MenuEvent>();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
        let _ = tx.unbounded_send(event);
    })));
    let ids = (
        options.id().clone(),
        about.id().clone(),
        quit.id().clone(),
        bring_back_item.id().clone(),
        updates.id().clone(),
    );
    cx.spawn(async move |cx| {
        while let Some(event) = rx.next().await {
            let id = event.id;
            cx.update(|cx| {
                if id == ids.0 {
                    open_options(cx);
                } else if id == ids.1 {
                    open_about(cx);
                } else if id == ids.2 {
                    quit_app(cx);
                } else if id == ids.3 {
                    bring_back(cx);
                } else if id == ids.4 {
                    open_options_at(Tab::Updates, cx);
                    if cx.global::<AppState>().updates.told(None).is_none() {
                        crate::updates::check_now(cx);
                    }
                } else {
                    interactions::menu_event(id.as_ref(), cx);
                }
            });
        }
    })
    .detach();

    cx.global_mut::<AppState>().tray = Some(Tray {
        icon,
        version,
        updates,
        options,
        about,
        bring_back: bring_back_item,
        quit,
    });
}

/// Refreshes texts and icon of the tray after a language, pet or update change.
pub fn refresh_tray(cx: &mut App) {
    let state = cx.global::<AppState>();
    if let Some(tray) = &state.tray {
        tray.version.set_text(version_text());
        tray.updates.set_text(updates_text(state));
        tray.options.set_text(t("tray.options"));
        tray.about.set_text(t("tray.about"));
        tray.bring_back.set_text(t("tray.bring_back"));
        tray.quit.set_text(t("tray.quit"));
        let _ = tray
            .icon
            .set_tooltip(Some(tf("app.tooltip", &[("pet", &state.pet.display_name)])));
        let _ = tray.icon.set_icon(tray_icon_for(&state.pet));
    }
}

pub fn quit_app(cx: &mut App) {
    cx.global::<AppState>().config.save();
    // Drop the tray icon first so it disappears from the notification area immediately.
    cx.global_mut::<AppState>().tray = None;
    cx.quit();
}

/// Mutates the config, saves it and re-applies it everywhere.
pub fn update_config(cx: &mut App, f: impl FnOnce(&mut Config)) {
    let before = cx.global::<AppState>().config.clone();
    let mut after = before.clone();
    f(&mut after);
    if after == before {
        return;
    }
    after.save();
    cx.global_mut::<AppState>().config = after.clone();

    if after.language != before.language {
        i18n::set_language(&after.language);
        refresh_tray(cx);
    }
    if after.start_with_windows != before.start_with_windows {
        platform::set_autostart(after.start_with_windows);
    }
    if after.updates != before.updates {
        refresh_tray(cx);
    }
    if after.updates.follow != before.updates.follow {
        crate::updates::check_now(cx);
    }
    let only_position = Config {
        position: before.position,
        chat_size: before.chat_size,
        ..after.clone()
    } == before;
    if !only_position {
        apply_to_pet_window(cx, None);
    }
    cx.refresh_windows();
}

fn apply_to_pet_window(cx: &mut App, pet: Option<Rc<Pet>>) {
    if let Some(handle) = cx.global::<AppState>().pet_window {
        let _ = handle.update(cx, |view, window, cx| view.apply_config(pet, window, cx));
    }
}

/// Chooses an assistant. If it can't be loaded, the current one stays.
pub fn choose_assistant(cx: &mut App, origin: Origin, dir: &Path, name: &str) {
    match Pet::load_dir(dir) {
        Ok(pet) => switch_pet(cx, pet, None, |c| {
            if origin == Origin::Bundled {
                c.pet_dir = None;
                c.bundled_pet = assistants::folder_name(dir);
            } else {
                c.pet_dir = Some(dir.to_path_buf());
            }
        }),
        Err(e) => {
            cx.global_mut::<AppState>().pet_error = Some((name.to_string(), e));
            cx.refresh_windows();
        }
    }
}

/// Loads the chosen assistant again, with its pictures.
pub fn reload_assistant(cx: &mut App) {
    let chosen = assistants::chosen_dir(&cx.global::<AppState>().config);
    let (pet, stand_in) = assistants::load(&chosen, &default_dir());
    switch_pet(cx, pet, stand_in, |_| {});
    refresh_assistants(cx);
}

/// Looks for assistants again, without blocking. If the chosen one was missing
/// and is there again, it comes back.
pub fn refresh_assistants(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    state.scans += 1;
    let scan = state.scans;
    let user = assistants::user_dir(&state.config);
    let chosen = state.config.pet_dir.clone();
    let found = cx
        .background_executor()
        .spawn(async move { assistants::scan(&pet::bundled_dir(), &user, chosen.as_deref()) });
    cx.spawn(async move |cx| {
        let found = found.await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            if state.scans != scan {
                return;
            }
            let back = state.stand_in.as_ref().is_some_and(|s| {
                found
                    .iter()
                    .any(|e| e.dir == s.missing && e.problem.is_none())
            });
            state.assistants = found;
            let chosen = assistants::chosen_dir(&state.config);
            if back && let Ok(pet) = Pet::load_dir(&chosen) {
                switch_pet(cx, pet, None, |_| {});
            }
            cx.refresh_windows();
        })
    })
    .detach();
}

/// Changes the user's assistants folder (`None`: the default one). Returns
/// false, and changes nothing, if the folder is itself an assistant.
pub fn set_assistants_dir(cx: &mut App, dir: Option<PathBuf>) -> bool {
    if dir.as_deref().is_some_and(assistants::is_assistant) {
        return false;
    }
    update_config(cx, |c| c.assistants_dir = dir);
    refresh_assistants(cx);
    true
}

fn switch_pet(cx: &mut App, pet: Pet, stand_in: Option<StandIn>, update: impl FnOnce(&mut Config)) {
    log_problems(&pet);
    let pet = Rc::new(pet);
    {
        let state = cx.global_mut::<AppState>();
        state.pet = pet.clone();
        state.pet_error = None;
        state.stand_in = stand_in;
    }
    update_config(cx, update);
    apply_to_pet_window(cx, Some(pet));
    refresh_tray(cx);
    cx.refresh_windows();
}

/// Debug builds can be tried without taking the keyboard from anyone, with
/// `BOTCITO_NO_FOCUS`.
pub fn takes_focus() -> bool {
    !(cfg!(debug_assertions) && std::env::var_os("BOTCITO_NO_FOCUS").is_some())
}

fn dialog_options(title: String, w: f32, h: f32, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(w), px(h)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        kind: WindowKind::Normal,
        focus: takes_focus(),
        show: true,
        is_resizable: false,
        is_minimizable: false,
        app_id: Some("botcito".into()),
        ..Default::default()
    }
}

/// Opens Options on a section.
pub fn open_options_at(tab: Tab, cx: &mut App) {
    cx.global_mut::<AppState>().options_tab = tab;
    open_options(cx);
}

pub fn open_options(cx: &mut App) {
    if let Some(handle) = cx.global::<AppState>().options_window
        && handle
            .update(cx, |_, window, cx| {
                window.activate_window();
                // The tab may be another one.
                cx.notify();
            })
            .is_ok()
    {
        return;
    }
    let task = cx.open_window(
        dialog_options(t("options.title"), 860., 800., cx),
        |window, cx| {
            cx.new(|cx| {
                // Follow Windows light/dark changes live.
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                OptionsView::new(window, cx)
            })
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            cx.update(|cx| cx.global_mut::<AppState>().options_window = Some(handle));
        }
    })
    .detach();
}

pub fn open_about(cx: &mut App) {
    if let Some(handle) = cx.global::<AppState>().about_window
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let task = cx.open_window(
        dialog_options(t("about.title"), 420., 400., cx),
        |window, cx| {
            cx.new(|cx| {
                cx.observe_window_appearance(window, |_, _, cx| cx.notify())
                    .detach();
                AboutView
            })
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            cx.update(|cx| cx.global_mut::<AppState>().about_window = Some(handle));
        }
    })
    .detach();
}

/// Opens the chat as if the pet had been clicked once (`--chat`, for testing).
pub fn open_chat_soon(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(1200))
            .await;
        cx.update(|cx| {
            if let Some(h) = cx.global::<AppState>().pet_window {
                let _ = h.update(cx, |v, window, cx| v.open_chat(window, cx));
            }
        });
    })
    .detach();
}

/// Debug builds: scripted checks without a mouse.
/// - `BOTCITO_THROW="x,y"`: after a moment, pulls the pet by that much (logical
///   px) and lets go; the time between drawn frames goes to stderr.
/// - `BOTCITO_CATCH="x,y"`: after a moment, starts "Catch me if you can" with a
///   pretend mouse that stays at that offset from the pet for 3 s, then leaves.
/// - `BOTCITO_PLAY=id`: the interaction that those two start, instead of theirs.
/// - `BOTCITO_LIST=1`: after a moment, opens the list of interactions.
/// - `BOTCITO_BRING_BACK=ms`: uses the tray's "Bring the pet back" that long
///   after the start.
#[cfg(debug_assertions)]
pub fn run_scripted_actions(cx: &mut App) {
    use crate::config::{CATCH_ME, SLINGSHOT};
    use crate::interactions::FakeMouse;
    let play = std::env::var("BOTCITO_PLAY").ok();
    let id = move |usual: &str| play.clone().unwrap_or_else(|| usual.to_string());
    let after = |ms: u64| std::time::Duration::from_millis(ms);
    if let Some((x, y)) = std::env::var("BOTCITO_THROW").ok().and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }) {
        let id = id(SLINGSHOT);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(after(1500)).await;
            cx.update(|cx| {
                if let Some(h) = cx.global::<AppState>().pet_window {
                    let _ = h.update(cx, |v, _, cx| v.play(&id, FakeMouse::Pull((x, y)), cx));
                }
            });
        })
        .detach();
    }
    if let Some((x, y)) = std::env::var("BOTCITO_CATCH").ok().and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }) {
        let id = id(CATCH_ME);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(after(1500)).await;
            cx.update(|cx| {
                if let Some(h) = cx.global::<AppState>().pet_window {
                    let _ = h.update(cx, |v, _, cx| v.play(&id, FakeMouse::Near((x, y)), cx));
                }
            });
        })
        .detach();
    }
    if std::env::var_os("BOTCITO_LIST").is_some() {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(after(1500)).await;
            cx.update(|cx| {
                if let Some(h) = cx.global::<AppState>().pet_window {
                    let _ = h.update(cx, |v, _, cx| v.open_list(cx));
                }
            });
        })
        .detach();
    }
    if let Some(ms) = std::env::var("BOTCITO_BRING_BACK")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(after(ms)).await;
            cx.update(bring_back);
        })
        .detach();
    }
}
