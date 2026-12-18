//! Interactions: ways to play with the assistant that take it out of its window
//! for a while. Each one is a plugin (see `docs/action-plugins.md`): it says
//! where the assistant goes and what to draw. Botcito finds the plugins, and
//! keeps the window, the mouse and the end. See
//! `openspec/changes/interaction-plugins`.

pub mod catalog;
mod guard;
mod list;
pub mod manifest;
mod runtime;
mod view;

#[cfg(test)]
mod recordings;

pub use catalog::{Origin, Plugin};
pub use list::{menu_event, open_list};
pub use manifest::Saved;
pub use runtime::{Code, CodeProblem, Failure, MAX_CODE};
#[cfg(debug_assertions)]
pub use view::FakeMouse;
pub use view::Launch;

use crate::app::{self, AppState};
use crate::recipes;
use action_plugin::{Drawing, Input, Step};
use gpui::App;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

/// A running interaction.
pub trait Play {
    fn tick(&mut self, input: &Input) -> Result<Step, Failure>;
    fn draw(&mut self, time: f64, scale: f32) -> Result<Drawing, Failure>;
}

/// How the user can grab the assistant while an interaction runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    /// Presses sooner than this after the start don't count.
    pub after: Duration,
    /// How far around the body a press counts, logical px.
    pub margin: f32,
}

/// Every plugin, in the order of the list.
pub fn scan(known: &[Plugin]) -> Vec<Plugin> {
    catalog::scan(&catalog::bundled_dir(), &catalog::user_dir(), known)
}

/// Looks at the plugin folders again without blocking, and then calls `then`.
pub fn refresh(cx: &mut App, then: impl FnOnce(&mut App) + 'static) {
    let known = cx.global::<AppState>().plugins.clone();
    let found = cx.background_executor().spawn(async move { scan(&known) });
    cx.spawn(async move |cx| {
        let found = found.await;
        cx.update(|cx| {
            if set_plugins(found, cx) {
                cx.global_mut::<AppState>().recipes_outdated = true;
                app::refresh_recipes(cx);
            }
            cx.refresh_windows();
            then(cx);
        });
    })
    .detach();
}

/// Takes the plugins that were found. Returns whether their animation actions
/// are others than before, and the recipes have to be read again.
fn set_plugins(mut found: Vec<Plugin>, cx: &mut App) -> bool {
    let state = cx.global_mut::<AppState>();
    for new in &mut found {
        // It may have failed, or been given another chance, meanwhile.
        if let Some(old) = state.plugins.iter().find(|old| new.same_files(old)) {
            new.failed = old.failed.clone();
        }
    }
    state.plugins = found;
    recipes::set_plugin_actions(catalog::actions(&state.plugins))
}

/// Whether the active plugin can start. Reads its files again if they changed,
/// so a plugin can be tried as soon as it is copied. It may change the pet of
/// the state, and the caller has to take it from there.
pub fn prepare_active(cx: &mut App) -> bool {
    let state = cx.global::<AppState>();
    let id = state.config.active_interaction.clone();
    if catalog::outdated(&state.plugins, &id) {
        let found = scan(&state.plugins);
        if set_plugins(found, cx) {
            let state = cx.global_mut::<AppState>();
            state.pet = Rc::new(state.pet.with_user_recipes());
        }
    }
    let plugins = &cx.global::<AppState>().plugins;
    catalog::find(plugins, &id).is_some_and(|p| p.ready().is_some())
}

/// Starts the plugin with that id. Returns false if it can't.
pub fn start(id: &str, launch: Launch, cx: &mut App) -> bool {
    let state = cx.global::<AppState>();
    let plugin = catalog::find(&state.plugins, id);
    let Some((manifest, code)) = plugin.and_then(Plugin::ready) else {
        return false;
    };
    let settings = manifest.values(state.config.interaction_settings.get(id));
    let (grab, code) = (manifest.grab, code.clone());
    let make = |start: &_| Ok(Box::new(code.start(start)?) as Box<dyn Play>);
    match view::open(launch, id.to_string(), grab, settings, make, cx) {
        Ok(()) => true,
        Err(why) => {
            failed(id, why, cx);
            false
        }
    }
}

/// An interaction was stopped because it went wrong. It stays so until the user
/// asks for it again.
fn failed(id: &str, why: Failure, cx: &mut App) {
    let text = why.message().text();
    eprintln!("botcito: the interaction \"{id}\" failed: {text}");
    let plugins = &mut cx.global_mut::<AppState>().plugins;
    if let Some(p) = plugins.iter_mut().find(|p| p.id() == Some(id)) {
        p.failed = Some(why);
    }
    cx.refresh_windows();
}

/// "Try again" on a plugin that failed.
pub fn retry(dir: &Path, cx: &mut App) {
    let plugins = &mut cx.global_mut::<AppState>().plugins;
    for p in plugins.iter_mut().filter(|p| p.dir == dir) {
        p.failed = None;
    }
    cx.refresh_windows();
}

/// Makes a plugin the active one. It does not start.
pub fn choose(id: &str, cx: &mut App) {
    app::update_config(cx, |c| c.active_interaction = id.to_string());
}
