// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod appearance;
mod assets;
mod assistant_import;
mod assistants;
mod chat;
mod claude;
mod config;
mod gaze;
mod i18n;
mod interactions;
mod overlay;
mod pet;
mod pet_data;
mod pet_view;
mod platform;
mod prefs;
mod problems;
mod recipe_copy;
mod recipes;
mod slingshot;
mod stalked;
mod windows_ui;

use pet_space::{flight, monitors};

use gpui::QuitMode;
use gpui_platform::application;

fn main() {
    // Debug builds may run next to an installed Botcito (screenshots with a
    // separate APPDATA); release builds always run as a single instance.
    let second_ok =
        cfg!(debug_assertions) && std::env::var_os("BOTCITO_ALLOW_SECOND_INSTANCE").is_some();
    if !platform::acquire_single_instance() && !second_ok {
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    application().with_assets(assets::Assets).run(move |cx| {
        cx.set_quit_mode(QuitMode::Explicit);
        app::run(cx);
        #[cfg(debug_assertions)]
        app::run_scripted_actions(cx);
        // Optional flags, handy for testing and screenshots.
        if args.iter().any(|a| a == "--options") {
            app::open_options(cx);
        }
        if args.iter().any(|a| a == "--about") {
            app::open_about(cx);
        }
        if args.iter().any(|a| a == "--chat") {
            app::open_chat_soon(cx);
        }
    });
}
