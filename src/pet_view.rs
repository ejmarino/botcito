//! The floating pet window: animation state machine, dragging and click handling.

use crate::app::AppState;
use crate::config::{IdleMode, Modifiers};
use crate::gaze::{self, Pose};
#[cfg(debug_assertions)]
use crate::interactions::FakeMouse;
use crate::interactions::{self, Launch};
use crate::pet::{CELL_H, CELL_W, FrameRef, Pet};
use crate::platform::{self, Handle};
use crate::prefs::Prefs;
use crate::recipes::Action;
use gpui::{
    App, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Render, Size,
    Styled, Task, Window, div, img, prelude::*, px, size,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Pixels the cursor must travel before a press becomes a drag instead of a click.
const DRAG_THRESHOLD: i32 = 4;
/// Floating idle mode: peak height (cell pixels) and period of the bob.
const FLOAT_AMPLITUDE: f32 = 8.0;
const FLOAT_PERIOD_SECS: f32 = 3.2;
/// Walking speed back home after a slingshot, logical px/s at 100% pet size.
const WALK_SPEED: f32 = 130.0;

/// Distance (in physical pixels at 100% pet size) the pet travels per running frame,
/// so the run cycle speeds up and slows down with the drag speed.
const DRAG_STRIDE: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anim {
    /// Still, first idle frame.
    Rest,
    /// Full idle row once (contains the blink).
    Blink,
    /// Waving once or twice (clicked while awake).
    Wave,
    /// Jump (clicked while asleep).
    Wake,
    /// Falling asleep (recipe `fall_asleep`: by default the waiting row's
    /// drowsy frames for v2 pets, the failed row slowed down for v1 pets).
    FallAsleep,
    /// Looping eyes-closed frames.
    Sleep,
    /// Waking up on its own: falling asleep played backwards.
    Stir,
    DragRight,
    DragLeft,
    /// Busy working on a reply (codex "running" row).
    Working,
    /// The user is typing in the chat (codex "review" row, looping).
    Review,
    /// Something went wrong in the chat (failed row once, then idle).
    Failed,
}

/// The recipe an `Anim` plays. `DragRight`/`DragLeft` as a timed animation
/// (walking home) play `walk_*`; while the pet is
/// dragged, `current_frame` picks `drag_*` frames by distance instead.
pub(crate) fn action_of(anim: Anim) -> Action {
    match anim {
        Anim::Rest => Action::Rest,
        Anim::Blink => Action::Blink,
        Anim::Wave => Action::Wave,
        Anim::Wake => Action::Wake,
        Anim::FallAsleep => Action::FallAsleep,
        Anim::Sleep => Action::Sleep,
        Anim::Stir => Action::Stir,
        Anim::DragRight => Action::WalkRight,
        Anim::DragLeft => Action::WalkLeft,
        Anim::Working => Action::ChatRunning,
        Anim::Review => Action::ChatTyping,
        Anim::Failed => Action::ChatFailed,
    }
}

/// Frame `(row, col)` of `anim` started at `start` with the pet's recipes,
/// and whether a one-shot animation has finished.
pub(crate) fn frame_at(
    pet: &Pet,
    anim: Anim,
    start: Instant,
    now: Instant,
) -> ((usize, usize), bool) {
    let recipe = pet.recipes.get(action_of(anim));
    let (col, finished) = recipe.frame(now.saturating_duration_since(start), None);
    ((recipe.row, col), finished)
}

/// Height (cell pixels) the sprite floats at in the "Floating" idle mode,
/// measured from `born`. Always >= 0; 0 in "Still" mode.
pub(crate) fn float_lift(born: Instant, now: Instant, mode: IdleMode) -> f32 {
    if mode != IdleMode::Floating {
        return 0.0;
    }
    let t = now.duration_since(born).as_secs_f32();
    let phase = t / FLOAT_PERIOD_SECS * std::f32::consts::TAU;
    FLOAT_AMPLITUDE * 0.5 * (1.0 - phase.cos())
}

/// The pet drawn in a `size` box: optional soft shadow on the ground and the
/// sprite lifted by `lift` cell pixels. Shared by the pet window and the chat
/// window so the pet looks pixel-identical in both.
pub(crate) fn sprite(
    pet: &Pet,
    which: FrameRef,
    sz: Size<Pixels>,
    lift: f32,
    shadow: bool,
) -> gpui::Div {
    let frame = pet.frame_ref(which);
    let scale = f32::from(sz.width) / CELL_W as f32;
    let mut root = div().relative().w(sz.width).h(sz.height);
    if shadow {
        // Shadow fades a little as the pet rises.
        let opacity = 1.0 - 0.35 * lift / FLOAT_AMPLITUDE;
        root = root.child(
            img(frame.shadow.clone())
                .absolute()
                .opacity(opacity)
                .top_0()
                .left_0()
                .size_full(),
        );
    }
    root.child(
        img(frame.image.clone())
            .absolute()
            .top(px(-lift * scale))
            .left_0()
            .size_full(),
    )
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    cursor_start: (i32, i32),
    window_start: (i32, i32),
    last_x: i32,
    last_pos: (i32, i32),
    /// Total distance travelled while dragging, drives the running frames.
    distance: f32,
    /// Running-cycle frame index shown while dragging.
    frame: usize,
    /// Distance steps (`distance / stride`) already turned into frames.
    consumed_steps: usize,
    last_step: Instant,
    moved: bool,
}

pub struct PetView {
    pub pet: Rc<Pet>,
    handle: Option<Handle>,
    anim: Anim,
    anim_start: Instant,
    last_interaction: Instant,
    next_blink: Instant,
    drag: Option<Drag>,
    shown: Option<FrameRef>,
    region_dirty: bool,
    /// Following the mouse with the look poses (v2 pets).
    gaze: gaze::Tracker,
    /// Waking up on its own while asleep.
    auto_wake: AutoWake,
    /// Pet scale times display scale factor, refreshed every tick.
    stride_scale: f32,
    redraw_until: Instant,
    last_tick: Instant,
    /// Reference time for the floating bob.
    born: Instant,
    /// Float offset (whole cell pixels) the current hit region was built for.
    region_float: i32,
    /// Recent consecutive clicks: only a lone one can open the chat.
    click_streak: u32,
    last_click: Instant,
    /// The slingshot overlay owns the pet right now.
    in_overlay: bool,
    /// The chat window owns the pet right now (this window is hidden).
    in_chat: bool,
    /// A lone click waiting to see whether a second one follows (double click).
    pending_click: Option<Instant>,
    /// Window positions (screen px) still to walk to after a slingshot, the
    /// next one last. Empty when it is not walking.
    walk_path: Vec<(f32, f32)>,
    /// Exact window position while walking (sub-pixel).
    walk_pos: (f32, f32),
    /// The last `AppState::layout_gen` this window reacted to.
    layout_gen: u64,
    _ticker: Task<()>,
}

/// How long a click waits for a possible second click before it counts as a
/// single click: the system double-click time, capped so the chat opens quickly.
pub(crate) fn double_click_window() -> Duration {
    platform::double_click_time().clamp(Duration::from_millis(200), Duration::from_millis(400))
}

/// Delay before waking up on its own: `minutes` times 0.75 to 1.25 (`r` in
/// 0..=1 picks where); `None` when the setting is off (0).
fn auto_wake_delay(minutes: u32, r: f64) -> Option<Duration> {
    (minutes > 0)
        .then(|| Duration::from_secs_f64(minutes as f64 * 60.0 * (0.75 + 0.5 * r.clamp(0.0, 1.0))))
}

/// When a sleeping pet wakes up on its own.
#[derive(Debug, Default, Clone, Copy)]
struct AutoWake {
    at: Option<Instant>,
}

impl AutoWake {
    /// Arms (or re-arms) from `now`; off when `minutes` is 0.
    fn arm(&mut self, now: Instant, minutes: u32, r: f64) {
        self.at = auto_wake_delay(minutes, r).map(|d| now + d);
    }

    fn cancel(&mut self) {
        self.at = None;
    }

    fn due(&self, now: Instant) -> bool {
        self.at.is_some_and(|t| now >= t)
    }
}

/// The settings in use.
fn prefs(cx: &App) -> Prefs {
    cx.global::<AppState>().prefs()
}

/// Random delay around the configured average (0.5x to 1.5x).
fn random_blink_delay(cx: &App) -> Duration {
    let avg_ms = prefs(cx).blink_every_secs * 1000;
    Duration::from_millis(fastrand::u64(avg_ms / 2..=avg_ms * 3 / 2))
}

/// Logical window size for a scale factor.
pub fn window_size(scale: f32) -> Size<Pixels> {
    size(px(CELL_W as f32 * scale), px(CELL_H as f32 * scale))
}

impl PetView {
    pub fn new(pet: Rc<Pet>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = platform::handle_of(window);
        let ticker = cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok(interval) = this.update_in(cx, |this, window, cx| this.tick(window, cx))
                else {
                    break;
                };
                cx.background_executor().timer(interval).await;
            }
        });
        let now = Instant::now();
        let mut view = Self {
            pet,
            handle,
            anim: Anim::Rest,
            anim_start: now,
            last_interaction: now,
            next_blink: now + random_blink_delay(cx),
            drag: None,
            shown: None,
            region_dirty: true,
            gaze: gaze::Tracker::new(),
            auto_wake: AutoWake::default(),
            stride_scale: 1.0,
            redraw_until: now,
            last_tick: now,
            born: now,
            region_float: 0,
            in_overlay: false,
            in_chat: false,
            pending_click: None,
            click_streak: 0,
            last_click: now,
            walk_path: Vec::new(),
            walk_pos: (0., 0.),
            layout_gen: cx.global::<AppState>().layout_gen,
            _ticker: ticker,
        };
        view.place_initially(window, cx);
        view
    }

    fn place_initially(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.handle else { return };
        platform::prepare_pet_window(h);
        let state = cx.global::<AppState>();
        let topmost = state.config.always_on_top;
        if let Some(r) = self.resting_rect(cx) {
            platform::set_window_rect(h, r);
            // Once more outside this update, when the window knows its scale.
            self.place(r, window, cx);
        }
        platform::set_topmost(h, topmost);
    }

    /// Where the pet belongs while it rests (see `Layout::resting_place`).
    fn resting_rect(&self, cx: &App) -> Option<platform::Rect> {
        let state = cx.global::<AppState>();
        state
            .layout
            .resting_place(state.config.position, &state.pet_shape())
    }

    /// The pet window at `(x, y)`, with the size it has on that monitor.
    fn rect_at(&self, (x, y): (i32, i32), cx: &App) -> platform::Rect {
        let state = cx.global::<AppState>();
        state.layout.pet_rect(&state.pet_shape(), [x, y])
    }

    /// Puts the window exactly at `r`, also when that changes its scale.
    fn place(&mut self, r: platform::Rect, window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.handle else { return };
        cx.spawn_in(window, async move |this, cx| {
            platform::place_window(h, r);
            let _ = this.update(cx, |this, cx| this.force_redraw(cx));
        })
        .detach();
    }

    /// Takes the resting pet to where it belongs, without saving anything:
    /// the saved position must survive a missing monitor.
    fn go_to_rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout_gen = cx.global::<AppState>().layout_gen;
        let Some(h) = self.handle else { return };
        if let Some(r) = self.resting_rect(cx)
            && platform::window_rect(h) != r
        {
            platform::move_window(h, r.x, r.y);
            self.place(r, window, cx);
        }
    }

    /// The user left the pet at `(x, y)`: it stays there, or at the nearest
    /// visible place, and that is its position from now on.
    fn leave_at(&mut self, pos: (i32, i32), window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.handle else { return };
        let r = self.rect_at(pos, cx);
        let state = cx.global::<AppState>();
        let r = state.layout.user_place(r, &state.pet_shape());
        if platform::window_rect(h) != r {
            platform::move_window(h, r.x, r.y);
            self.place(r, window, cx);
        }
        crate::app::update_config(cx, |c| c.position = Some([r.x, r.y]));
    }

    /// Stops walking home. The pet stays where the user interrupted it.
    fn interrupt_walk(&mut self, cx: &mut Context<Self>) {
        if self.walk_path.is_empty() {
            return;
        }
        self.walk_path.clear();
        if let Some(h) = self.handle {
            let r = platform::window_rect(h);
            crate::app::update_config(cx, |c| c.position = Some([r.x, r.y]));
        }
    }

    fn physical_size(&self, window: &Window, cx: &App) -> (i32, i32) {
        let scale = prefs(cx).scale;
        let s = window_size(scale);
        let f = window.scale_factor();
        (
            (f32::from(s.width) * f).round() as i32,
            (f32::from(s.height) * f).round() as i32,
        )
    }

    /// Moving, or in an overlay: new recipes wait until it ends.
    pub fn busy(&self) -> bool {
        self.in_overlay || self.drag.is_some() || !self.walk_path.is_empty()
    }

    /// The same pet with other recipes: it goes on with what it was doing.
    pub fn set_recipes(&mut self, pet: Rc<Pet>, cx: &mut Context<Self>) {
        self.pet = pet;
        self.force_redraw(cx);
    }

    /// Re-applies size, always-on-top, shadow and pet after a settings change.
    pub fn apply_config(
        &mut self,
        pet: Option<Rc<Pet>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pet) = pet {
            self.pet = pet;
            self.gaze.reset();
            self.set_anim(Anim::Wave);
        }
        if let Some(h) = self.handle {
            let cfg = cx.global::<AppState>().config.clone();
            let old = platform::window_rect(h);
            let (w, hh) = self.physical_size(window, cx);
            // With the chat open, the chat does it (see `ChatView::follow_size`).
            if (w, hh) != (old.w, old.h) && !self.in_chat {
                let state = cx.global::<AppState>();
                let shape = state.pet_shape();
                let mut rect = state.layout.resized(old, (w, hh), &shape);
                if !self.in_overlay {
                    let own_place = cfg.position.is_some_and(|p| {
                        let at = state.layout.pet_rect(&shape, p);
                        state.layout.is_valid(shape.body_at(at))
                    });
                    if own_place {
                        crate::app::update_config(cx, |c| c.position = Some([rect.x, rect.y]));
                    } else if let Some(r) = self.resting_rect(cx) {
                        rect = r;
                    }
                }
                // Resizing synchronously here (inside a gpui update) re-enters gpui's
                // WM_SIZE handling while the app is borrowed, and the renderer keeps the
                // old size until something else redraws. Resize from a separate task.
                cx.spawn_in(window, async move |this, cx| {
                    platform::place_window(h, rect);
                    let _ = this.update(cx, |this, cx| this.force_redraw(cx));
                })
                .detach();
            }
            platform::set_topmost(h, cfg.always_on_top);
        }
        if self.anim == Anim::Sleep {
            // The auto-wake setting may have changed: count again from now.
            let minutes = prefs(cx).auto_wake_minutes;
            self.auto_wake.arm(Instant::now(), minutes, fastrand::f64());
        }
        self.force_redraw(cx);
    }

    /// Redraws (and rebuilds the hit region) on every tick for a short while.
    fn force_redraw(&mut self, cx: &mut Context<Self>) {
        self.region_dirty = true;
        self.shown = None;
        self.redraw_until = Instant::now() + Duration::from_millis(400);
        cx.notify();
    }

    fn set_anim(&mut self, anim: Anim) {
        if self.anim != anim {
            if anim != Anim::Sleep {
                // Any wake-up cancels the pending self wake-up.
                self.auto_wake.cancel();
            }
            self.anim = anim;
            self.anim_start = Instant::now();
        }
    }

    /// Current `(row, col)` and whether a non-looping animation finished.
    fn current_frame(&self, now: Instant) -> ((usize, usize), bool) {
        if let (Some(drag), Anim::DragLeft | Anim::DragRight) = (self.drag, self.anim) {
            let action = if self.anim == Anim::DragLeft {
                Action::DragLeft
            } else {
                Action::DragRight
            };
            let recipe = self.pet.recipes.get(action);
            return ((recipe.row, recipe.cycle(drag.frame)), false);
        }
        frame_at(&self.pet, self.anim, self.anim_start, now)
    }

    /// The frame to draw: the animation's cell, or a look pose while the
    /// resting pet follows the mouse.
    fn shown_frame(&self, now: Instant) -> FrameRef {
        let ((r, c), _) = self.current_frame(now);
        match (self.anim, self.gaze.pose()) {
            (Anim::Rest, Some(Pose::Dir(d))) => FrameRef::Look(d),
            (Anim::Rest, Some(Pose::Idle)) => {
                let (r, c) = self.pet.recipes.gaze.deadzone;
                FrameRef::Cell(r, c)
            }
            _ => FrameRef::Cell(r, c),
        }
    }

    /// Feeds the gaze tracker one cursor sample when gaze can run, pauses it
    /// during one-shot animations and resets it otherwise.
    fn update_gaze(&mut self, now: Instant, cx: &App) {
        let state = cx.global::<AppState>();
        let allowed = gaze_allowed(GazeGate {
            has_look: self.pet.has_look(),
            option_on: state.prefs().gaze_follow,
            chat_window: self.in_chat || state.chat_window.is_some(),
            busy: self.in_overlay || self.drag.is_some() || !self.walk_path.is_empty(),
            asleep: self.is_asleep(),
        });
        if !allowed {
            self.gaze.reset();
            return;
        }
        if !matches!(self.anim, Anim::Rest | Anim::Blink) {
            // One-shot animation (wave, wake, review...): keep the state, no
            // sampling; it resumes when the pet is back at rest.
            return;
        }
        let Some(h) = self.handle else { return };
        let r = platform::window_rect(h);
        let (sx, sy) = (r.w as f32 / CELL_W as f32, r.h as f32 / CELL_H as f32);
        let (bx0, by0, bx1, by1) = self.pet.body;
        let eye = (
            r.x as f32 + (bx0 + bx1) as f32 / 2.0 * sx,
            r.y as f32 + (by0 as f32 + 0.3 * (by1 - by0) as f32) * sy,
        );
        let grow = r.h / 2;
        let deadzone = (r.x - grow, r.y - grow, r.x + r.w + grow, r.y + r.h + grow);
        self.gaze
            .set_step(Duration::from_millis(self.pet.recipes.gaze.step_ms));
        self.gaze.update(now, platform::cursor_pos(), eye, deadzone);
    }

    /// How far up (in cell pixels) the sprite is lifted right now. Always >= 0 so
    /// the feet never go below the window; 0 in "still" mode.
    fn float_offset(&self, now: Instant, cx: &App) -> f32 {
        float_lift(self.born, now, prefs(cx).idle_mode)
    }

    fn is_asleep(&self) -> bool {
        matches!(self.anim, Anim::FallAsleep | Anim::Sleep)
    }

    fn on_press(&mut self, _: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.handle else { return };
        if self.in_overlay || self.in_chat {
            return;
        }
        let cursor = platform::cursor_pos();
        let r = platform::window_rect(h);
        self.interrupt_walk(cx);
        let cfg = &cx.global::<AppState>().config;
        let (keys, active) = (cfg.interaction_keys, cfg.active_interaction.clone());
        let held = platform::modifiers_down();
        if press_action(Button::Left, held, keys, Place::Desktop) == Press::Start {
            let ready = interactions::prepare_active(cx);
            // With the animations of the interaction, if they were just read.
            self.pet = cx.global::<AppState>().pet.clone();
            let launch = Launch {
                pet: self.pet.clone(),
                pet_handle: h,
                pet_rect: r,
                cursor,
                #[cfg(debug_assertions)]
                fake_mouse: None,
            };
            if ready && interactions::start(&active, launch, cx) {
                self.in_overlay = true;
                self.drag = None;
                self.pending_click = None;
                self.click_streak = 0;
                self.last_interaction = Instant::now();
                return;
            }
        }
        self.drag = Some(Drag {
            cursor_start: cursor,
            window_start: (r.x, r.y),
            last_x: cursor.0,
            last_pos: cursor,
            distance: 0.0,
            frame: 0,
            consumed_steps: 0,
            last_step: Instant::now(),
            moved: false,
        });
    }

    /// The right button: with the keys held, the list of interactions. The pet
    /// goes on with what it was doing.
    fn on_right_press(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let place = if self.in_chat {
            Place::Chat
        } else if self.in_overlay || self.drag.is_some() {
            Place::Busy
        } else {
            Place::Desktop
        };
        let keys = cx.global::<AppState>().config.interaction_keys;
        let held = platform::modifiers_down();
        if press_action(Button::Right, held, keys, place) == Press::List {
            self.open_list(cx);
        }
    }

    pub fn open_list(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.handle {
            cx.defer(move |cx| interactions::open_list(h, cx));
        }
    }

    /// Debug builds: an interaction without a mouse (`BOTCITO_THROW`, `BOTCITO_CATCH`).
    #[cfg(debug_assertions)]
    pub fn play(&mut self, id: &str, fake_mouse: FakeMouse, cx: &mut Context<Self>) {
        let Some(h) = self.handle else { return };
        let r = platform::window_rect(h);
        let launch = Launch {
            pet: self.pet.clone(),
            pet_handle: h,
            pet_rect: r,
            cursor: (r.x + r.w / 2, r.y + r.h / 2),
            fake_mouse: Some(fake_mouse),
        };
        self.in_overlay = interactions::start(id, launch, cx);
    }

    /// Advances the running cycle in proportion to the distance dragged, but never
    /// faster than the configured frame-rate limit. Excess distance is dropped so
    /// the animation stops as soon as the mouse does.
    fn advance_drag_frame(&self, drag: &mut Drag, now: Instant, cx: &App) {
        let stride = (DRAG_STRIDE * self.stride_scale).max(1.0);
        let steps = (drag.distance / stride) as usize;
        if steps <= drag.consumed_steps {
            return;
        }
        let max_fps = prefs(cx).drag_max_fps;
        if max_fps == 0 {
            drag.frame += steps - drag.consumed_steps;
        } else {
            let min_gap = Duration::from_secs_f32(1.0 / max_fps as f32);
            if now.duration_since(drag.last_step) < min_gap {
                return;
            }
            drag.frame += 1;
        }
        drag.consumed_steps = steps;
        drag.last_step = now;
    }

    /// Called by the overlay of an interaction when it ends.
    pub fn end_overlay(
        &mut self,
        outcome: crate::overlay::Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.in_overlay = false;
        let now = Instant::now();
        self.last_interaction = now;
        let Some(h) = self.handle else { return };
        if let crate::overlay::Outcome::Caught { x, y, cursor } = outcome {
            // Grabbed mid-air: keep following the mouse as a regular drag.
            platform::move_window(h, x, y);
            self.walk_path.clear();
            self.drag = Some(Drag {
                cursor_start: cursor,
                window_start: (x, y),
                last_x: cursor.0,
                last_pos: cursor,
                distance: 0.0,
                frame: 0,
                consumed_steps: 0,
                last_step: now,
                moved: true,
            });
            self.set_anim(Anim::DragRight);
        }
        if let crate::overlay::Outcome::Settled { x, y } = outcome {
            self.walk_path.clear();
            self.set_anim(Anim::Rest);
            self.next_blink = now + random_blink_delay(cx);
            self.leave_at((x, y), window, cx);
        }
        if let crate::overlay::Outcome::Interrupted = outcome {
            self.walk_path.clear();
            self.set_anim(Anim::Rest);
            self.next_blink = now + random_blink_delay(cx);
            self.go_to_rest(window, cx);
        }
        if let crate::overlay::Outcome::Landed { x, y, home } = outcome {
            // "Gets up" with a jump first, then maybe walks back to where it was released.
            self.set_anim(Anim::Wake);
            if let Some(home) = home {
                let state = cx.global::<AppState>();
                let reachable = |at| {
                    let r = self.rect_at(at, cx);
                    state.layout.user_place(r, &state.pet_shape())
                };
                let (r, home) = (reachable((x, y)), reachable(home));
                let ((x, y), home) = ((r.x, r.y), (home.x, home.y));
                platform::move_window(h, x, y);
                self.place(r, window, cx);
                self.walk_path = self.way_home(r, home, cx);
                self.walk_pos = (x as f32, y as f32);
                crate::app::update_config(cx, |c| c.position = Some([home.0, home.1]));
            } else {
                self.leave_at((x, y), window, cx);
            }
        }
        platform::set_visible(h, true);
        self.force_redraw(cx);
    }

    /// The window positions to walk through from `r` to `home` without hiding
    /// where no monitor is, the first one last.
    fn way_home(&self, r: platform::Rect, home: (i32, i32), cx: &App) -> Vec<(f32, f32)> {
        let state = cx.global::<AppState>();
        let body = state.pet_shape().body_at(r);
        let travel = state.layout.travel(state.config.slingshot_range, body);
        let origin = (travel.overlay.x as f32, travel.overlay.y as f32);
        let mut path: Vec<(f32, f32)> = travel
            .area
            .route(
                body.moved(-origin.0, -origin.1),
                (home.0 - r.x) as f32,
                (home.1 - r.y) as f32,
            )
            .into_iter()
            .map(|(dx, dy)| (r.x as f32 + dx, r.y as f32 + dy))
            .collect();
        path.reverse();
        path
    }

    /// Moves one step along `walk_path`. Returns true while still walking.
    fn walk(&mut self, dt: f32, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (Some(&target), Some(h)) = (self.walk_path.last(), self.handle) else {
            return false;
        };
        let (dx, dy) = (target.0 - self.walk_pos.0, target.1 - self.walk_pos.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let step = WALK_SPEED * self.stride_scale * dt;
        if dist <= step.max(1.0) {
            let at = (target.0.round() as i32, target.1.round() as i32);
            platform::move_window(h, at.0, at.1);
            self.walk_pos = target;
            self.walk_path.pop();
            if !self.walk_path.is_empty() {
                return true;
            }
            self.place(self.rect_at(at, cx), window, cx);
            self.set_anim(Anim::Rest);
            return false;
        }
        self.walk_pos.0 += dx / dist * step;
        self.walk_pos.1 += dy / dist * step;
        platform::move_window(
            h,
            self.walk_pos.0.round() as i32,
            self.walk_pos.1.round() as i32,
        );
        if dx.abs() > 2.0 {
            self.set_anim(if dx < 0. {
                Anim::DragLeft
            } else {
                Anim::DragRight
            });
        }
        true
    }

    fn on_click(&mut self) {
        let now = Instant::now();
        self.last_interaction = now;
        if now.duration_since(self.last_click) > Duration::from_millis(600) {
            self.click_streak = 0;
        }
        self.last_click = now;
        self.click_streak += 1;
        if self.pending_click.take().is_none() && self.click_streak == 1 {
            // Maybe the first half of a double click: `tick` decides.
            self.pending_click = Some(now);
            return;
        }
        if self.is_asleep() {
            self.set_anim(Anim::Wake);
        } else {
            self.set_anim(Anim::Wave);
        }
    }

    /// Chat activity while the chat is minimized (the pet is in its own
    /// window): restarts the fall-asleep timer, and wakes a sleeping pet.
    pub fn note_activity(&mut self) {
        self.last_interaction = Instant::now();
        if self.is_asleep() {
            self.set_anim(Anim::Wake);
        }
    }

    /// A single click (no second click followed): open the chat around the pet.
    pub fn open_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.handle else { return };
        if self.is_asleep() {
            self.set_anim(Anim::Wake);
        }
        if let Some(chat) = cx.global::<AppState>().chat_window {
            // The chat is minimized: restore it; it comes back around the pet.
            // ShowWindow re-enters gpui, so do it after this update.
            cx.spawn(async move |_, _| platform::restore(chat)).detach();
            return;
        }
        self.in_chat = true;
        self.interrupt_walk(cx);
        crate::chat::open(
            crate::chat::OpenRequest {
                pet: self.pet.clone(),
                pet_handle: h,
                pet_rect: platform::window_rect(h),
                scale_factor: window.scale_factor(),
                anim: self.anim,
                anim_start: self.anim_start,
                born: self.born,
            },
            cx,
        );
    }

    /// Called by a minimized chat window being restored: hands the pet over
    /// (window rect and current animation), or `None` while the pet is busy.
    pub fn resume_chat(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<(platform::Rect, Anim, Instant)> {
        let h = self.handle?;
        if self.in_chat || self.in_overlay || self.drag.is_some() {
            return None;
        }
        self.in_chat = true;
        self.interrupt_walk(cx);
        self.pending_click = None;
        if self.is_asleep() {
            self.set_anim(Anim::Wake);
        }
        Some((platform::window_rect(h), self.anim, self.anim_start))
    }

    /// Called by the chat window when it closes: the pet is on its own again at
    /// `pos`, showing `anim` (started at `anim_start`) exactly as the chat drew
    /// it. Only if the user `moved` the chat is that the pet's new position;
    /// otherwise it goes where it belongs, which is normally where it was.
    pub fn end_chat(
        &mut self,
        pos: (i32, i32),
        moved: bool,
        (anim, anim_start): (Anim, Instant),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.in_chat = false;
        self.gaze.reset();
        let now = Instant::now();
        self.last_interaction = now;
        self.next_blink = now + random_blink_delay(cx);
        self.anim = match anim {
            Anim::Rest | Anim::Blink | Anim::Wave | Anim::Wake => anim,
            _ => Anim::Rest,
        };
        self.anim_start = if self.anim == anim { anim_start } else { now };
        if let Some(h) = self.handle {
            platform::move_window(h, pos.0, pos.1);
            if moved {
                self.leave_at(pos, window, cx);
            } else {
                self.go_to_rest(window, cx);
            }
        }
        self.force_redraw(cx);
    }

    /// Advances the state machine. Returns the delay until the next tick.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Duration {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;
        if self.in_overlay || self.in_chat {
            return Duration::from_millis(50);
        }
        if let Some(t) = self.pending_click
            && now.duration_since(t) >= double_click_window()
        {
            self.pending_click = None;
            self.open_chat(window, cx);
            return Duration::from_millis(50);
        }
        if self.drag.is_none() && self.layout_gen != cx.global::<AppState>().layout_gen {
            // The monitors changed (or the pet was called back).
            if !self.walk_path.is_empty() {
                self.walk_path.clear();
                self.set_anim(Anim::Rest);
            }
            self.go_to_rest(window, cx);
        }
        self.stride_scale = prefs(cx).scale * window.scale_factor();
        if let Some(mut drag) = self.drag {
            let cursor = platform::cursor_pos();
            if !platform::primary_button_down() {
                self.drag = None;
                if drag.moved {
                    self.last_interaction = now;
                    self.set_anim(Anim::Rest);
                    self.next_blink = now + random_blink_delay(cx);
                    if let Some(h) = self.handle {
                        let r = platform::window_rect(h);
                        self.leave_at((r.x, r.y), window, cx);
                    }
                } else {
                    self.on_click();
                }
            } else {
                let dx = cursor.0 - drag.cursor_start.0;
                let dy = cursor.1 - drag.cursor_start.1;
                if !drag.moved && (dx.abs() > DRAG_THRESHOLD || dy.abs() > DRAG_THRESHOLD) {
                    drag.moved = true;
                    self.set_anim(if dx < 0 {
                        Anim::DragLeft
                    } else {
                        Anim::DragRight
                    });
                }
                if drag.moved {
                    if let Some(h) = self.handle {
                        platform::move_window(
                            h,
                            drag.window_start.0 + dx,
                            drag.window_start.1 + dy,
                        );
                    }
                    let (lx, ly) = drag.last_pos;
                    drag.distance +=
                        (((cursor.0 - lx).pow(2) + (cursor.1 - ly).pow(2)) as f32).sqrt();
                    drag.last_pos = cursor;
                    self.advance_drag_frame(&mut drag, now, cx);
                    let step = cursor.0 - drag.last_x;
                    if step > 1 {
                        self.set_anim(Anim::DragRight);
                        drag.last_x = cursor.0;
                    } else if step < -1 {
                        self.set_anim(Anim::DragLeft);
                        drag.last_x = cursor.0;
                    }
                }
                self.drag = Some(drag);
            }
        } else {
            let sleep_after = Duration::from_secs(prefs(cx).sleep_after_secs);
            if self.anim == Anim::Sleep && self.auto_wake.due(now) {
                self.set_anim(Anim::Stir);
                self.last_interaction = now;
            }
            let (_, finished) = self.current_frame(now);
            let walking = !self.walk_path.is_empty() && !matches!(self.anim, Anim::Wake);
            if walking {
                self.last_interaction = now;
                if !self.walk(dt, window, cx) {
                    self.next_blink = now + random_blink_delay(cx);
                }
            } else if finished {
                match self.anim {
                    Anim::FallAsleep => {
                        self.set_anim(Anim::Sleep);
                        let minutes = prefs(cx).auto_wake_minutes;
                        self.auto_wake.arm(now, minutes, fastrand::f64());
                    }
                    _ => {
                        self.set_anim(Anim::Rest);
                        self.next_blink = now + random_blink_delay(cx);
                    }
                }
            }
            if !self.walk_path.is_empty() {
                // Busy getting up or walking home.
            } else if !self.is_asleep() && now.duration_since(self.last_interaction) >= sleep_after
            {
                self.set_anim(Anim::FallAsleep);
            } else if self.anim == Anim::Rest && now >= self.next_blink && !self.gaze.following() {
                self.set_anim(Anim::Blink);
            }
        }

        let was_following = self.gaze.following();
        self.update_gaze(now, cx);
        if was_following && !self.gaze.following() {
            self.next_blink = now + random_blink_delay(cx);
        }

        let frame = self.shown_frame(now);
        if now < self.redraw_until {
            self.region_dirty = true;
        }
        let float = self.float_offset(now, cx);
        if float.round() as i32 != self.region_float {
            self.region_dirty = true;
        }
        if self.shown != Some(frame) || self.region_dirty {
            self.shown = Some(frame);
            self.update_region(window, cx);
            cx.notify();
        } else if self.anim == Anim::Sleep || float > 0.0 {
            cx.notify(); // floating "z"s / bobbing
        }

        if self.drag.is_some() {
            Duration::from_millis(8)
        } else {
            Duration::from_millis(33)
        }
    }

    fn update_region(&mut self, window: &Window, cx: &App) {
        self.region_dirty = false;
        let (Some(h), Some(which)) = (self.handle, self.shown) else {
            return;
        };
        let shadow = prefs(cx).shadow;
        let frame = self.pet.frame_ref(which);
        let runs = if shadow {
            &frame.runs_with_shadow
        } else {
            &frame.runs
        };
        let (w, hh) = self.physical_size(window, cx);
        if runs.is_empty() {
            platform::clear_window_region(h);
            return;
        }
        let sx = w as f32 / CELL_W as f32;
        let sy = hh as f32 / CELL_H as f32;
        // The sprite is drawn lifted by the float offset; the shadow stays on the ground.
        let lift = self.float_offset(Instant::now(), cx).round() as i32;
        self.region_float = lift;
        let mut runs = runs.clone();
        if lift > 0 {
            runs.extend(frame.runs.iter().filter_map(|&(y, x0, x1)| {
                let y = y as i32 - lift;
                (y >= 0).then_some((y as u16, x0, x1))
            }));
            runs.sort_unstable();
        }
        if self.anim == Anim::Sleep {
            // Keep the "z"s area clickable/visible.
            let zx0 = (CELL_W * 6 / 10) as u16;
            for y in 0..(CELL_H / 3) as u16 {
                runs.push((y, zx0, CELL_W as u16));
            }
            runs.sort_unstable();
        }
        platform::set_window_region(h, &runs, sx, sy);
    }
}

impl Render for PetView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let frame = self.shown_frame(now);
        let cfg = prefs(cx);
        let sz = window_size(cfg.scale);
        let lift = self.float_offset(now, cx);

        let mut root = div()
            .id("pet")
            .relative()
            .w(sz.width)
            .h(sz.height)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_press))
            .child(
                sprite(&self.pet, frame, sz, lift, cfg.shadow)
                    .absolute()
                    .top_0()
                    .left_0(),
            );

        if self.anim == Anim::Sleep {
            let t = now.duration_since(self.anim_start).as_secs_f32();
            for i in 0..3 {
                // Each "z" rises and fades over 2.4 s, staggered.
                let phase = ((t + i as f32 * 0.8) % 2.4) / 2.4;
                let font = (10.0 + phase * 10.0) * cfg.scale.max(0.5);
                let x = sz.width * (0.66 + phase * 0.18);
                let y = sz.height * (0.28 - phase * 0.24);
                root = root.child(
                    div()
                        .absolute()
                        .left(x)
                        .top(y)
                        .text_size(px(font))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(gpui::hsla(0.58, 0.55, 0.62, 1.0 - phase))
                        .child("z"),
                );
            }
        }
        root
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Button {
    Left,
    Right,
}

/// Where the pet is when it is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// On its own: resting, asleep, walking home, or with the chat minimized.
    Desktop,
    /// In the open chat.
    Chat,
    /// Being dragged, or in an interaction (which catches the left button).
    Busy,
}

/// What a press on the pet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    /// A click or a drag.
    Plain,
    /// Starts the active interaction.
    Start,
    /// Opens the list of interactions.
    List,
    Nothing,
}

/// The keys of the interactions (`keys`) count when exactly those are held.
pub(crate) fn press_action(button: Button, held: Modifiers, keys: Modifiers, at: Place) -> Press {
    let with_keys = !keys.is_empty() && held == keys;
    match (button, at) {
        (_, Place::Busy) => Press::Nothing,
        (Button::Left, _) if !with_keys => Press::Plain,
        (Button::Left, Place::Desktop) => Press::Start,
        (Button::Right, Place::Desktop) if with_keys => Press::List,
        _ => Press::Nothing,
    }
}

/// What decides whether the pet may follow the mouse at all.
#[derive(Debug, Clone, Copy)]
struct GazeGate {
    /// The pet has the 16 look poses (codex-pet v2).
    has_look: bool,
    /// "Follow the mouse with its eyes" is on.
    option_on: bool,
    /// A chat window exists, open (pet inside it) or minimized.
    chat_window: bool,
    /// Dragged, in the slingshot or "Catch me" overlay, or walking home.
    busy: bool,
    /// Asleep or falling asleep.
    asleep: bool,
}

/// Gaze runs, and the cursor is sampled for it, only when this is true.
fn gaze_allowed(g: GazeGate) -> bool {
    g.has_look && g.option_on && !g.chat_window && !g.busy && !g.asleep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::row;

    #[test]
    fn the_keys_held_decide_what_a_press_does() {
        use Button::{Left, Right};
        use Place::{Busy, Chat, Desktop};
        let none = Modifiers::default();
        let ctrl = Modifiers { ctrl: true, ..none };
        let alt = Modifiers { alt: true, ..none };
        let both = Modifiers { alt: true, ..ctrl };
        let press = |button, held, at| press_action(button, held, ctrl, at);
        assert_eq!(press(Left, ctrl, Desktop), Press::Start);
        assert_eq!(press(Right, ctrl, Desktop), Press::List);
        // Exactly those keys, not more and not others.
        for held in [none, alt, both] {
            assert_eq!(press(Left, held, Desktop), Press::Plain, "{held:?}");
            assert_eq!(press(Right, held, Desktop), Press::Nothing, "{held:?}");
        }
        // With the chat open the keys do nothing, and without them all is as usual.
        assert_eq!(press(Left, ctrl, Chat), Press::Nothing);
        assert_eq!(press(Right, ctrl, Chat), Press::Nothing);
        assert_eq!(press(Left, none, Chat), Press::Plain);
        assert_eq!(press(Left, alt, Chat), Press::Plain);
        for button in [Left, Right] {
            assert_eq!(press(button, ctrl, Busy), Press::Nothing);
        }
        // Off: no keys chosen never matches a press without keys.
        for held in [none, ctrl] {
            assert_eq!(press_action(Left, held, none, Desktop), Press::Plain);
            assert_eq!(press_action(Right, held, none, Desktop), Press::Nothing);
            assert_eq!(press_action(Left, held, none, Chat), Press::Plain);
        }
    }

    #[test]
    fn gaze_runs_only_for_an_awake_free_v2_pet_with_the_option_on() {
        let ok = GazeGate {
            has_look: true,
            option_on: true,
            chat_window: false,
            busy: false,
            asleep: false,
        };
        assert!(gaze_allowed(ok));
        for g in [
            GazeGate {
                has_look: false,
                ..ok
            },
            GazeGate {
                option_on: false,
                ..ok
            },
            GazeGate {
                chat_window: true,
                ..ok
            },
            GazeGate { busy: true, ..ok },
            GazeGate { asleep: true, ..ok },
        ] {
            assert!(!gaze_allowed(g), "{g:?}");
        }
    }

    /// `(row, [(col, ms)], looping)` of every animation. Guide states use the
    /// codex-pet guide's per-frame timings exactly; Botcito-only partial uses
    /// keep the values documented in design D11 of `pet-gaze-autowake`.
    fn expected(anim: Anim) -> (usize, Vec<(usize, u64)>, bool) {
        // Guide: `n` frames of `each` ms, the last one `last` ms.
        let guide = |n: usize, each: u64, last: u64| {
            (0..n)
                .map(|c| (c, if c + 1 == n { last } else { each }))
                .collect::<Vec<_>>()
        };
        match anim {
            // Guide states.
            Anim::Blink => (
                row::IDLE,
                vec![(0, 280), (1, 110), (2, 110), (3, 140), (4, 140), (5, 320)],
                false,
            ),
            Anim::DragRight => (row::RUNNING_RIGHT, guide(8, 120, 220), true),
            Anim::DragLeft => (row::RUNNING_LEFT, guide(8, 120, 220), true),
            Anim::Wave => {
                let once = guide(4, 140, 280);
                (row::WAVING, [once.clone(), once].concat(), false)
            }
            Anim::Wake => (row::JUMPING, guide(5, 140, 280), false),
            Anim::Working => (row::RUNNING, guide(6, 120, 220), true),
            // The user typing: taking notes (review cols 0-2, ping-pong); its
            // ending (cols 3-5) is the recipe's outro.
            Anim::Review => (
                row::REVIEW,
                vec![(0, 150), (1, 150), (2, 150), (1, 150)],
                true,
            ),
            Anim::Failed => (row::FAILED, guide(8, 140, 240), false),
            // Botcito-only partial uses, not timed by the guide.
            Anim::Rest => (row::IDLE, vec![(0, 1000)], true),
            Anim::FallAsleep => (
                row::FAILED,
                vec![(0, 260), (1, 260), (2, 300), (3, 360), (4, 500)],
                false,
            ),
            Anim::Sleep => (row::FAILED, vec![(4, 1200), (5, 1200)], true),
            Anim::Stir => (
                row::FAILED,
                vec![(4, 500), (3, 360), (2, 300), (1, 260), (0, 260)],
                false,
            ),
        }
    }

    /// The default recipe an animation plays (v1 pet: no look poses).
    fn played(anim: Anim, has_look: bool) -> (usize, Vec<(usize, u64)>, bool) {
        let r = crate::recipes::default_recipe(action_of(anim), has_look);
        if r.looped.is_empty() {
            (r.row, r.intro, false)
        } else {
            assert!(r.intro.is_empty(), "{anim:?}");
            (r.row, r.looped, true)
        }
    }

    #[test]
    fn every_animation_uses_the_pinned_timings() {
        for anim in [
            Anim::Rest,
            Anim::Blink,
            Anim::Wave,
            Anim::Wake,
            Anim::FallAsleep,
            Anim::Sleep,
            Anim::Stir,
            Anim::DragRight,
            Anim::DragLeft,
            Anim::Working,
            Anim::Review,
            Anim::Failed,
        ] {
            assert_eq!(played(anim, false), expected(anim), "{anim:?}");
        }
    }

    #[test]
    fn v2_pets_sleep_on_the_waiting_row_with_slow_timings() {
        let check = |anim, frames: &[(usize, u64)], looping| {
            assert_eq!(
                played(anim, true),
                (row::WAITING, frames.to_vec(), looping),
                "{anim:?}"
            );
        };
        check(Anim::FallAsleep, &[(0, 500), (1, 500), (2, 500)], false);
        check(Anim::Sleep, &[(3, 1200), (4, 1200), (5, 1600)], true);
        check(Anim::Stir, &[(2, 250), (1, 250), (0, 250)], false);
        // One breath takes about 4 s.
        let breath: u64 = played(Anim::Sleep, true).1.iter().map(|f| f.1).sum();
        assert_eq!(breath, 4000);
        // Everything else is the same as for v1 pets.
        for anim in [Anim::Rest, Anim::Blink, Anim::Review, Anim::Failed] {
            assert_eq!(played(anim, true), played(anim, false), "{anim:?}");
        }
        // v1 pets keep the failed-row sleep.
        assert_eq!(played(Anim::Sleep, false).0, row::FAILED);
    }

    #[test]
    fn auto_wake_delay_is_off_at_zero_and_within_a_quarter() {
        assert_eq!(auto_wake_delay(0, 0.5), None);
        let min = Duration::from_secs(15 * 60 * 3 / 4);
        let max = Duration::from_secs(15 * 60 * 5 / 4);
        assert_eq!(auto_wake_delay(15, 0.0), Some(min));
        assert_eq!(auto_wake_delay(15, 1.0), Some(max));
        for _ in 0..100 {
            let d = auto_wake_delay(15, fastrand::f64()).unwrap();
            assert!(d >= min && d <= max);
        }
    }

    #[test]
    fn auto_wake_fires_once_due_and_not_after_cancel() {
        let now = Instant::now();
        let mut w = AutoWake::default();
        assert!(!w.due(now + Duration::from_secs(3600)));
        w.arm(now, 5, 0.0);
        assert!(!w.due(now + Duration::from_secs(224)));
        assert!(w.due(now + Duration::from_secs(225)));
        w.cancel();
        assert!(!w.due(now + Duration::from_secs(3600)));
        w.arm(now, 0, 0.5);
        assert!(!w.due(now + Duration::from_secs(3600)), "off");
    }
}
