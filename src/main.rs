// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod i18n;
mod overlay;
mod pet;
mod pet_view;
mod platform;
mod slingshot;
mod stalked;
mod windows_ui;

use gpui::QuitMode;
use gpui_platform::application;

fn main() {
    if !platform::acquire_single_instance() {
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    application().run(move |cx| {
        cx.set_quit_mode(QuitMode::Explicit);
        app::run(cx);
        // Optional flags, handy for testing and screenshots.
        if args.iter().any(|a| a == "--options") {
            app::open_options(cx);
        }
        if args.iter().any(|a| a == "--about") {
            app::open_about(cx);
        }
    });
}
