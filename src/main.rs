// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod i18n;
mod pet;
mod pet_view;
mod platform;
mod windows_ui;

use gpui::QuitMode;
use gpui_platform::application;

fn main() {
    application().run(|cx| {
        cx.set_quit_mode(QuitMode::Explicit);
        app::run(cx);
    });
}
