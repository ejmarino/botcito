//! Light/dark theme resolution. Every themed view calls [`apply`] at the start
//! of its render; colour helpers then read [`dark`]. Rendering happens on one
//! thread, one window at a time, so a single flag is enough.
//!
//! "System" follows Windows live: gpui reports appearance changes
//! (`WM_SETTINGCHANGE` / `ImmersiveColorSet`) and the views re-render.

use crate::app::AppState;
use crate::config::ThemePref;
use gpui::{App, Window, WindowAppearance};
use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(false);

/// Whether `window` should be dark right now.
pub fn resolve(window: &Window, cx: &App) -> bool {
    match cx.global::<AppState>().config.theme {
        ThemePref::Light => false,
        ThemePref::Dark => true,
        ThemePref::System => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

/// Resolves the theme for `window` and makes it current for colour helpers.
pub fn apply(window: &Window, cx: &App) -> bool {
    let dark = resolve(window, cx);
    DARK.store(dark, Ordering::Relaxed);
    if let Some(h) = crate::platform::handle_of(window) {
        crate::platform::set_dark_frame(h, dark);
    }
    dark
}

/// The theme made current by the last [`apply`].
pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Picks the light or dark variant.
pub fn pick<T>(light: T, dark_value: T) -> T {
    if dark() { dark_value } else { light }
}
