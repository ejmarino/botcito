//! Shared plumbing for the full-screen effect overlays (slingshot, "Catch me if you can").
//!
//! An overlay is a transparent, topmost window covering one monitor or all of
//! them (see `monitors::Travel`). It ignores the mouse except right over the pet (so the pet can be
//! grabbed), takes over drawing the pet while it exists, and hands the pet back
//! to the small pet window with an [`Outcome`] when it closes.

use crate::app::AppState;
use crate::pet_view::PetView;
use crate::platform::{self, Handle, Rect};
use gpui::{
    App, AppContext, Bounds, BoxShadow, Context, Div, Hsla, Render, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point,
    px, size,
};
use std::cell::Cell;
use std::rc::Rc;

/// What the pet window should do once an overlay closes. Positions are the pet
/// window's top-left corner in screen physical pixels.
pub enum Outcome {
    /// Nothing happened (e.g. a slingshot pull that was too short).
    Cancelled,
    /// Came to rest after a slingshot flight; `home` is where it was released.
    Landed { x: i32, y: i32, home: (i32, i32) },
    /// Grabbed with the mouse: continue as a regular drag from `cursor`.
    Caught { x: i32, y: i32, cursor: (i32, i32) },
    /// Calmly stopped here (end of "Catch me if you can").
    Settled { x: i32, y: i32 },
    /// The monitors changed (or the pet was called back): it goes to the place
    /// where a resting pet belongs.
    Interrupted,
}

/// Opens an overlay over `area` (screen physical px) with the view built by `build`.
pub fn open<V: Render + 'static>(
    area: Rect,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) {
    let options = WindowOptions {
        // Placed precisely (in physical pixels) right after creation.
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(area.w as f32), px(area.h as f32)),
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
        // An overlay never has the focus, and gpui draws such windows at 30 fps.
        inactive_frame_interval: None,
        ..Default::default()
    };
    let made: Rc<Cell<Option<Handle>>> = Default::default();
    let made_in = made.clone();
    let task = cx.open_window(options, move |window, cx| {
        if let Some(h) = platform::handle_of(window) {
            made_in.set(Some(h));
            platform::prepare_pet_window(h);
            platform::make_click_through(h);
            platform::set_window_rect(h, area);
        }
        cx.new(|cx| build(window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(e) = task.await {
            eprintln!("botcito: could not open an overlay window: {e:#}");
        } else if let Some(h) = made.get() {
            // gpui resizes the window if its scale changed on the way.
            platform::place_window(h, area);
        }
    })
    .detach();
}

/// A round, blurred puff of smoke or gas, `size` logical px across, centred at
/// `(x, y)` (logical px). `glow` is the colour of its soft border.
pub fn smoke_puff(x: f32, y: f32, size: f32, color: Hsla, glow: Hsla) -> Div {
    div()
        .absolute()
        .left(px(x - size / 2.))
        .top(px(y - size / 2.))
        .size(px(size))
        .rounded_full()
        .bg(color)
        .shadow(vec![
            BoxShadow::new(px(0.), px(0.), glow)
                .blur_radius(px(size * 0.9))
                .spread_radius(px(size * 0.15)),
        ])
}

/// Closes the overlay window and gives the pet back to the pet window.
pub fn finish(outcome: Outcome, window: &mut Window, cx: &mut App) {
    let pet_window: Option<WindowHandle<PetView>> = cx.global::<AppState>().pet_window;
    window.remove_window();
    cx.defer(move |cx| {
        if let Some(handle) = pet_window {
            let _ = handle.update(cx, |view, window, cx| view.end_overlay(outcome, window, cx));
        }
    });
}

/// Lets the user grab the pet while an overlay owns it.
pub struct Catcher {
    overlay: Option<Handle>,
    button_was_down: bool,
}

impl Catcher {
    pub fn new(window: &Window) -> Self {
        Self {
            overlay: platform::handle_of(window),
            // The press that started the overlay may still be held.
            button_was_down: true,
        }
    }

    /// `body` is the pet's solid box in overlay coordinates (physical px). The
    /// overlay stops letting clicks through only while the cursor is over it, so
    /// the grabbing press is not delivered to the window underneath. Returns the
    /// cursor (screen px) when a new press lands on the pet.
    pub fn check(
        &mut self,
        area: Rect,
        body: (f32, f32, f32, f32),
        pad: f32,
    ) -> Option<(i32, i32)> {
        self.check_if(true, area, body, pad)
    }

    /// Like [`check`](Self::check), but presses only count when `enabled`;
    /// otherwise they are still swallowed (not passed to the window below).
    pub fn check_if(
        &mut self,
        enabled: bool,
        area: Rect,
        body: (f32, f32, f32, f32),
        pad: f32,
    ) -> Option<(i32, i32)> {
        let (sx, sy) = platform::cursor_pos();
        let (x, y) = ((sx - area.x) as f32, (sy - area.y) as f32);
        let over_pet =
            x >= body.0 - pad && x <= body.2 + pad && y >= body.1 - pad && y <= body.3 + pad;
        if let Some(h) = self.overlay {
            platform::set_click_through(h, !over_pet);
        }
        let down = platform::primary_button_down();
        let pressed = down && !self.button_was_down;
        self.button_was_down = down;
        (enabled && pressed && over_pet).then_some((sx, sy))
    }
}
