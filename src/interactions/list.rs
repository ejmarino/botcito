//! The list that the right button opens on the assistant: a menu of Windows
//! with the interactions that can be used. See design D10 of
//! `openspec/changes/interaction-plugins`.

use super::Plugin;
use crate::app::{self, AppState};
use crate::i18n::t;
use crate::platform::{self, Handle};
use crate::windows_ui::Tab;
use gpui::App;
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};

/// Ids of the lines, next to the ones of the tray menu.
const CHOOSE: &str = "interaction:";
const OPTIONS: &str = "interaction-options";

/// The lines of the list: id, name, and whether it is the active one.
fn lines(plugins: &[Plugin], active: &str) -> Vec<(String, String, bool)> {
    let usable = plugins.iter().filter_map(|p| p.ready());
    usable
        .map(|(m, _)| (m.id.clone(), m.name.text(), m.id == active))
        .collect()
}

fn menu(plugins: &[Plugin], active: &str) -> Menu {
    let menu = Menu::new();
    let lines = lines(plugins, active);
    for (id, name, is_active) in &lines {
        // A single "&" would underline the next letter.
        let name = name.replace('&', "&&");
        let id = format!("{CHOOSE}{id}");
        let _ = menu.append(&CheckMenuItem::with_id(id, name, true, *is_active, None));
    }
    if lines.is_empty() {
        let _ = menu.append(&MenuItem::new(t("interactions.list_empty"), false, None));
    }
    let options = MenuItem::with_id(OPTIONS, t("interactions.list_options"), true, None);
    let _ = menu.append_items(&[&PredefinedMenuItem::separator(), &options]);
    menu
}

/// Looks for plugins again and opens the list where the mouse is, over the
/// assistant's window `h`.
pub fn open_list(h: Handle, cx: &mut App) {
    if std::mem::replace(&mut cx.global_mut::<AppState>().list_open, true) {
        return;
    }
    super::refresh(cx, move |cx| {
        let state = cx.global::<AppState>();
        let menu = menu(&state.plugins, &state.config.active_interaction);
        // Windows runs its own loop while a menu is open, and everything else
        // goes on inside it: it can't be in the middle of an update.
        cx.spawn(async move |cx| {
            platform::show_menu(&menu, h);
            cx.update(|cx| cx.global_mut::<AppState>().list_open = false);
        })
        .detach();
    });
}

/// Something was chosen in a menu. Returns false if it is not from the list.
pub fn menu_event(id: &str, cx: &mut App) -> bool {
    if let Some(id) = id.strip_prefix(CHOOSE) {
        super::choose(id, cx);
    } else if id == OPTIONS {
        cx.global_mut::<AppState>().options_tab = Tab::Interactions;
        app::open_options(cx);
    } else {
        return false;
    }
    true
}
