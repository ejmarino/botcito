//! Slingshot mode: hold the configured keys, press the pet, pull back and let go.
//!
//! While it lasts, a transparent click-through overlay covers the work area of the
//! monitor. gpui draws everything there: the fork and rubber band, a dotted
//! trajectory preview, the pet in flight, a smoke trail, sparks and shock rings
//! when it slams into the screen edges. The small pet window is hidden meanwhile
//! and gets the final position back when the pet comes to rest.
//!
//! All physics run in physical pixels relative to the overlay's top-left corner;
//! tunables are expressed in logical pixels and multiplied by the scale factor.

use crate::app::AppState;
use crate::pet::{CELL_H, CELL_W, Pet, row};
use crate::pet_view::PetView;
use crate::platform::{self, Handle, Rect};
use gpui::{
    App, AppContext, Bounds, BoxShadow, Context, Hsla, IntoElement, ParentElement, PathBuilder,
    Render, Styled, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, canvas, div, hsla, img, point, px, size,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Longest pull, logical px.
const MAX_PULL: f32 = 260.0;
/// Spring constant: launch speed = pull * sqrt(STIFFNESS / mass).
const STIFFNESS: f32 = 170.0;
/// Logical px/s².
const GRAVITY: f32 = 2600.0;
const WALL_BOUNCE: f32 = 0.6;
const FLOOR_BOUNCE: f32 = 0.42;
/// Impact speed (logical px/s) above which the edges throw sparks.
const SPARK_SPEED: f32 = 1300.0;
/// Speed (logical px/s) above which the pet leaves a smoke trail.
const SMOKE_SPEED: f32 = 260.0;
/// Solid-pixel area of Otto's idle frame: Otto at 100% has mass 1.
const REFERENCE_AREA: f32 = 10422.0;
/// Pulls shorter than this (logical px) cancel the shot.
const MIN_PULL: f32 = 12.0;
/// Safety net: never keep the overlay longer than this.
const MAX_FLIGHT: Duration = Duration::from_secs(15);

/// What the pet window should do once the slingshot ends.
pub enum Outcome {
    /// The pull was too short; nothing moved.
    Cancelled,
    /// Pet window top-left (screen, physical px) where it came to rest, and
    /// where it was released from (the "home" it may walk back to).
    Landed { x: i32, y: i32, home: (i32, i32) },
    /// Grabbed with the mouse mid-flight: pet window top-left and the cursor
    /// (screen, physical px). The pet window continues as a normal drag.
    Caught { x: i32, y: i32, cursor: (i32, i32) },
}

pub struct Launch {
    pub pet: Rc<Pet>,
    pub pet_handle: Handle,
    /// Pet window rectangle at the moment of the press (screen, physical px).
    pub pet_rect: Rect,
    /// Cursor at the moment of the press (screen, physical px).
    pub anchor: (i32, i32),
}

/// Opens the overlay and starts aiming.
pub fn start(launch: Launch, cx: &mut App) {
    let r = launch.pet_rect;
    let area = platform::work_area_at(r.x + r.w / 2, r.y + r.h / 2);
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
        ..Default::default()
    };
    let task = cx.open_window(options, move |window, cx| {
        if let Some(h) = platform::handle_of(window) {
            platform::prepare_pet_window(h);
            platform::make_click_through(h);
            platform::set_window_rect(h, area);
        }
        cx.new(|cx| SlingshotView::new(launch, area, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(e) = task.await {
            eprintln!("botcito: could not open the slingshot overlay: {e:#}");
        }
    })
    .detach();
}

enum Phase {
    Aim,
    Flight,
    Landed(Instant),
}

struct Smoke {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    born: Instant,
    life: f32,
}

struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    born: Instant,
    life: f32,
}

struct Ring {
    x: f32,
    y: f32,
    strength: f32,
    born: Instant,
}

pub struct SlingshotView {
    pet: Rc<Pet>,
    pet_handle: Handle,
    pet_hidden: bool,
    /// The overlay's own window, to let clicks through except over the pet.
    overlay_handle: Option<Handle>,
    /// Primary button state on the previous tick (to detect new presses).
    button_was_down: bool,
    area: Rect,
    /// Overlay scale factor (physical px per logical px).
    sf: f32,
    /// Pet window size and solid body box inside it, physical px.
    win: (f32, f32),
    body: (f32, f32, f32, f32),
    start: (f32, f32),
    anchor: (f32, f32),
    pos: (f32, f32),
    vel: (f32, f32),
    mass: f32,
    phase: Phase,
    launched_at: Instant,
    /// Window top-left (overlay px) at the moment of release.
    release_pos: (f32, f32),
    /// When the slingshot keys were let go while aiming.
    keys_released_at: Option<Instant>,
    /// Flight pose: facing direction and running-cycle position (in frames).
    facing_right: bool,
    flail_phase: f32,
    settling_since: Option<Instant>,
    last_tick: Instant,
    last_smoke: Instant,
    smoke: Vec<Smoke>,
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    finished: bool,
    _ticker: Task<()>,
}

fn rand_range(lo: f32, hi: f32) -> f32 {
    lo + fastrand::f32() * (hi - lo)
}

impl SlingshotView {
    fn new(launch: Launch, area: Rect, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let ticker = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                let Ok(keep_going) = this.update_in(cx, |this, window, cx| this.tick(window, cx))
                else {
                    break;
                };
                if !keep_going {
                    break;
                }
            }
        });
        let r = launch.pet_rect;
        let sx = r.w as f32 / CELL_W as f32;
        let sy = r.h as f32 / CELL_H as f32;
        let (bx0, by0, bx1, by1) = launch.pet.body;
        let scale = cx.global::<AppState>().config.scale;
        let mass = (launch.pet.area as f32 * scale * scale / REFERENCE_AREA).clamp(0.15, 6.0);
        let start = ((r.x - area.x) as f32, (r.y - area.y) as f32);
        let now = Instant::now();
        Self {
            pet: launch.pet,
            pet_handle: launch.pet_handle,
            pet_hidden: false,
            overlay_handle: platform::handle_of(window),
            button_was_down: true,
            area,
            sf: window.scale_factor(),
            win: (r.w as f32, r.h as f32),
            body: (
                bx0 as f32 * sx,
                by0 as f32 * sy,
                bx1 as f32 * sx,
                by1 as f32 * sy,
            ),
            start,
            anchor: (
                (launch.anchor.0 - area.x) as f32,
                (launch.anchor.1 - area.y) as f32,
            ),
            pos: start,
            vel: (0., 0.),
            mass,
            phase: Phase::Aim,
            launched_at: now,
            release_pos: start,
            keys_released_at: None,
            facing_right: true,
            flail_phase: 0.0,
            settling_since: None,
            last_tick: now,
            last_smoke: now,
            smoke: Vec::new(),
            sparks: Vec::new(),
            rings: Vec::new(),
            finished: false,
            _ticker: ticker,
        }
    }

    /// Window position adjusted so the pet's body lies inside the work area.
    fn clamped_to_area(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (bx0, by0, bx1, by1) = self.body;
        let (w, h) = (self.area.w as f32, self.area.h as f32);
        (
            x.clamp(-bx0, (w - bx1).max(-bx0)),
            y.clamp(-by0, (h - by1).max(-by0)),
        )
    }

    /// While the pet is airborne (or knocked out), a new press on it grabs it.
    /// The overlay only stops letting clicks through while the cursor is over the
    /// pet, so that press is not delivered to the window underneath.
    fn try_catch(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (sx, sy) = platform::cursor_pos();
        let (x, y) = ((sx - self.area.x) as f32, (sy - self.area.y) as f32);
        let pad = 8. * self.sf;
        let (bx0, by0, bx1, by1) = self.body;
        let over_pet = x >= self.pos.0 + bx0 - pad
            && x <= self.pos.0 + bx1 + pad
            && y >= self.pos.1 + by0 - pad
            && y <= self.pos.1 + by1 + pad;
        if let Some(h) = self.overlay_handle {
            platform::set_click_through(h, !over_pet);
        }
        let down = platform::primary_button_down();
        let pressed = down && !self.button_was_down;
        self.button_was_down = down;
        if pressed && over_pet {
            let px_ = self.area.x + self.pos.0.round() as i32;
            let py_ = self.area.y + self.pos.1.round() as i32;
            self.finish(
                Outcome::Caught {
                    x: px_,
                    y: py_,
                    cursor: (sx, sy),
                },
                window,
                cx,
            );
            return true;
        }
        false
    }

    fn pull(&self) -> (f32, f32) {
        (self.pos.0 - self.start.0, self.pos.1 - self.start.1)
    }

    fn launch_velocity(&self) -> (f32, f32) {
        let k = (STIFFNESS / self.mass).sqrt();
        let (px_, py_) = self.pull();
        (-px_ * k, -py_ * k)
    }

    fn body_center(&self) -> (f32, f32) {
        (
            self.pos.0 + (self.body.0 + self.body.2) / 2.,
            self.pos.1 + (self.body.1 + self.body.3) / 2.,
        )
    }

    /// Returns false once the overlay is gone.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.finished {
            return false;
        }
        self.sf = window.scale_factor();
        // Hide the real pet only once the overlay had a chance to draw it.
        if !self.pet_hidden {
            platform::set_visible(self.pet_handle, false);
            self.pet_hidden = true;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.05);
        self.last_tick = now;

        if !matches!(self.phase, Phase::Aim) && self.try_catch(window, cx) {
            return false;
        }
        match self.phase {
            Phase::Aim => {
                let (cx_, cy_) = platform::cursor_pos();
                let mut dx = (cx_ - self.area.x) as f32 - self.anchor.0;
                let mut dy = (cy_ - self.area.y) as f32 - self.anchor.1;
                let len = (dx * dx + dy * dy).sqrt();
                let max = MAX_PULL * self.sf;
                if len > max {
                    dx *= max / len;
                    dy *= max / len;
                }
                self.pos = (self.start.0 + dx, self.start.1 + dy);
                if !platform::primary_button_down() {
                    // Released the mouse: launch (checked before the keys, since people
                    // often let go of both at almost the same time).
                    if len < MIN_PULL * self.sf {
                        self.finish(Outcome::Cancelled, window, cx);
                        return false;
                    }
                    self.vel = self.launch_velocity();
                    self.release_pos = self.clamped_to_area(self.pos);
                    self.phase = Phase::Flight;
                    self.facing_right = self.vel.0 >= 0.;
                    self.launched_at = now;
                } else {
                    // Letting go of the slingshot keys while still holding the mouse
                    // cancels the shot. A short grace period avoids cancelling when the
                    // keys are released a hair before the mouse button.
                    let keys = cx.global::<AppState>().config.slingshot_keys;
                    let held = platform::modifiers_down();
                    let keys_held = (!keys.ctrl || held.ctrl)
                        && (!keys.alt || held.alt)
                        && (!keys.shift || held.shift)
                        && (!keys.meta || held.meta);
                    if keys_held {
                        self.keys_released_at = None;
                    } else {
                        let since = *self.keys_released_at.get_or_insert(now);
                        if now.duration_since(since) > Duration::from_millis(60) {
                            self.finish(Outcome::Cancelled, window, cx);
                            return false;
                        }
                    }
                }
            }
            Phase::Flight => {
                // Fixed small sub-steps keep fast bounces stable.
                let steps = (dt / 0.004).ceil().max(1.0) as usize;
                for _ in 0..steps {
                    self.step(dt / steps as f32, now);
                }
                self.emit_smoke(now);
                self.update_flail(dt, cx);
                if now.duration_since(self.launched_at) > MAX_FLIGHT {
                    self.phase = Phase::Landed(now);
                }
            }
            Phase::Landed(since) => {
                if now.duration_since(since) > Duration::from_millis(700) {
                    let x = self.area.x + self.pos.0.round() as i32;
                    let y = self.area.y + self.pos.1.round() as i32;
                    let home = (
                        self.area.x + self.release_pos.0.round() as i32,
                        self.area.y + self.release_pos.1.round() as i32,
                    );
                    self.finish(Outcome::Landed { x, y, home }, window, cx);
                    return false;
                }
            }
        }
        self.update_particles(dt, now);
        cx.notify();
        true
    }

    fn step(&mut self, dt: f32, now: Instant) {
        let sf = self.sf;
        let (w, h) = (self.area.w as f32, self.area.h as f32);
        self.vel.1 += GRAVITY * sf * dt;
        let drag = (1.0 - 0.12 * dt).max(0.0);
        self.vel.0 *= drag;
        self.vel.1 *= drag;
        self.pos.0 += self.vel.0 * dt;
        self.pos.1 += self.vel.1 * dt;

        let (bx0, by0, bx1, by1) = self.body;
        let mid_y = self.pos.1 + (by0 + by1) / 2.;
        let mid_x = self.pos.0 + (bx0 + bx1) / 2.;
        if self.pos.0 + bx0 < 0. {
            self.pos.0 = -bx0;
            if self.vel.0 < 0. {
                self.impact(-self.vel.0, (0., mid_y), (1., 0.), now);
                self.vel.0 = -self.vel.0 * WALL_BOUNCE;
            }
        }
        if self.pos.0 + bx1 > w {
            self.pos.0 = w - bx1;
            if self.vel.0 > 0. {
                self.impact(self.vel.0, (w, mid_y), (-1., 0.), now);
                self.vel.0 = -self.vel.0 * WALL_BOUNCE;
            }
        }
        if self.pos.1 + by0 < 0. {
            self.pos.1 = -by0;
            if self.vel.1 < 0. {
                self.impact(-self.vel.1, (mid_x, 0.), (0., 1.), now);
                self.vel.1 = -self.vel.1 * WALL_BOUNCE;
            }
        }
        let on_floor = self.pos.1 + by1 >= h - 0.5;
        if self.pos.1 + by1 > h {
            self.pos.1 = h - by1;
            if self.vel.1 > 0. {
                self.impact(self.vel.1, (mid_x, h), (0., -1.), now);
                self.vel.1 = -self.vel.1 * FLOOR_BOUNCE;
                if self.vel.1.abs() < 140. * sf {
                    self.vel.1 = 0.;
                }
            }
        }
        if on_floor {
            // Ground friction.
            self.vel.0 *= (1.0 - 3.0 * dt).max(0.0);
            let resting = self.vel.1 == 0. && self.vel.0.abs() < 30. * sf;
            match (resting, self.settling_since) {
                (true, None) => self.settling_since = Some(now),
                (true, Some(t)) if now.duration_since(t) > Duration::from_millis(250) => {
                    self.vel = (0., 0.);
                    self.phase = Phase::Landed(now);
                }
                (false, _) => self.settling_since = None,
                _ => {}
            }
        } else {
            self.settling_since = None;
        }
    }

    /// Reacts to hitting an edge at `speed` (physical px/s) at point `at` with
    /// surface normal `n` (pointing back into the screen).
    fn impact(&mut self, speed: f32, at: (f32, f32), n: (f32, f32), now: Instant) {
        let sf = self.sf;
        let threshold = SPARK_SPEED * sf;
        if speed > threshold {
            let power = speed / threshold;
            let count = (8.0 + (power - 1.0) * 18.0).min(42.0) as usize;
            for _ in 0..count {
                let along = rand_range(-1.0, 1.0) * 650. * sf * power.min(2.5);
                let out = rand_range(150., 750.) * sf * power.min(2.5);
                self.sparks.push(Spark {
                    x: at.0,
                    y: at.1,
                    vx: n.0 * out + n.1.abs() * along,
                    vy: n.1 * out + n.0.abs() * along,
                    born: now,
                    life: rand_range(0.25, 0.6),
                });
            }
            self.rings.push(Ring {
                x: at.0,
                y: at.1,
                strength: power.min(3.0),
                born: now,
            });
        } else if speed > 450. * sf {
            // Soft landing: a little puff of dust.
            for _ in 0..5 {
                self.smoke.push(Smoke {
                    x: at.0 + rand_range(-20., 20.) * sf,
                    y: at.1 - 4. * sf,
                    vx: n.0 * rand_range(40., 120.) * sf + n.1.abs() * rand_range(-120., 120.) * sf,
                    vy: n.1 * rand_range(40., 120.) * sf,
                    size: rand_range(8., 14.) * sf,
                    born: now,
                    life: rand_range(0.4, 0.7),
                });
            }
        }
    }

    /// Turns towards the horizontal direction of travel and advances the
    /// arm/leg cycle in proportion to the speed (capped by the drag fps limit).
    fn update_flail(&mut self, dt: f32, cx: &App) {
        let sf = self.sf;
        // Hysteresis so a near-vertical flight does not flicker left/right.
        if self.vel.0 > 40. * sf {
            self.facing_right = true;
        } else if self.vel.0 < -40. * sf {
            self.facing_right = false;
        }
        let speed = (self.vel.0 * self.vel.0 + self.vel.1 * self.vel.1).sqrt();
        let mut fps = (speed / (120. * sf)).clamp(6., 24.);
        let limit = cx.global::<AppState>().config.drag_max_fps;
        if limit > 0 {
            fps = fps.min(limit as f32);
        }
        self.flail_phase += fps * dt;
    }

    fn emit_smoke(&mut self, now: Instant) {
        let speed = (self.vel.0 * self.vel.0 + self.vel.1 * self.vel.1).sqrt();
        if speed < SMOKE_SPEED * self.sf
            || now.duration_since(self.last_smoke) < Duration::from_millis(14)
        {
            return;
        }
        self.last_smoke = now;
        let (cx_, cy_) = self.body_center();
        let sf = self.sf;
        // Emit a bit behind the pet, against the direction of travel.
        let back = (-self.vel.0 / speed, -self.vel.1 / speed);
        let behind = (self.body.2 - self.body.0) * 0.3;
        self.smoke.push(Smoke {
            x: cx_ + back.0 * behind + rand_range(-6., 6.) * sf,
            y: cy_ + back.1 * behind + rand_range(-6., 6.) * sf,
            vx: back.0 * 60. * sf + rand_range(-25., 25.) * sf,
            vy: back.1 * 60. * sf + rand_range(-25., 25.) * sf,
            size: rand_range(10., 16.) * sf * (speed / (1500. * sf)).clamp(0.6, 1.6),
            born: now,
            life: rand_range(0.6, 1.0),
        });
    }

    fn update_particles(&mut self, dt: f32, now: Instant) {
        let sf = self.sf;
        for s in &mut self.smoke {
            s.vy -= 35. * sf * dt; // smoke rises
            s.vx *= (1.0 - 1.5 * dt).max(0.);
            s.x += s.vx * dt;
            s.y += s.vy * dt;
        }
        for s in &mut self.sparks {
            s.vy += GRAVITY * 0.55 * sf * dt;
            s.vx *= (1.0 - 1.2 * dt).max(0.);
            s.x += s.vx * dt;
            s.y += s.vy * dt;
        }
        self.smoke
            .retain(|s| now.duration_since(s.born).as_secs_f32() < s.life);
        self.sparks
            .retain(|s| now.duration_since(s.born).as_secs_f32() < s.life);
        self.rings
            .retain(|r| now.duration_since(r.born).as_secs_f32() < 0.45);
    }

    fn finish(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        self.finished = true;
        let pet_window: Option<WindowHandle<PetView>> = cx.global::<AppState>().pet_window;
        window.remove_window();
        cx.defer(move |cx| {
            if let Some(handle) = pet_window {
                let _ = handle.update(cx, |view, window, cx| {
                    view.end_slingshot(outcome, window, cx)
                });
            }
        });
    }

    /// Pet frame for the current phase (no dedicated "scared" row exists).
    fn face(&self) -> (usize, usize) {
        match self.phase {
            // Worried eyes while being pulled back.
            Phase::Aim => (row::FAILED, 2),
            // Flying: face the direction of travel, flailing arms and legs
            // (the running rows), faster the faster it goes.
            Phase::Flight if self.settling_since.is_none() => {
                let r = if self.facing_right {
                    row::RUNNING_RIGHT
                } else {
                    row::RUNNING_LEFT
                };
                let count = self.pet.rows.get(r).map_or(1, |f| f.len()).max(1);
                (r, self.flail_phase as usize % count)
            }
            // Knocked out on the floor.
            _ => (row::FAILED, 5),
        }
    }
}

/// A stroked straight line to paint on the canvas, in logical px.
struct Line {
    from: (f32, f32),
    to: (f32, f32),
    width: f32,
    color: Hsla,
}

impl Render for SlingshotView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_trajectory = cx.global::<AppState>().config.slingshot_trajectory;
        let sf = window.scale_factor();
        let l = |v: f32| v / sf;
        let now = Instant::now();
        let mut root = div().size_full().relative();

        // Smoke goes behind everything.
        for s in &self.smoke {
            let t = (now.duration_since(s.born).as_secs_f32() / s.life).clamp(0., 1.);
            let size = s.size * (1.0 + 2.4 * t);
            let alpha = 0.30 * (1.0 - t) * (1.0 - t);
            let color = hsla(0.08, 0.08, 0.86 - 0.12 * t, alpha);
            root = root.child(
                div()
                    .absolute()
                    .left(px(l(s.x - size / 2.)))
                    .top(px(l(s.y - size / 2.)))
                    .size(px(l(size)))
                    .rounded_full()
                    .bg(color)
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), hsla(0.08, 0.08, 0.9, alpha * 0.7))
                            .blur_radius(px(l(size * 0.9)))
                            .spread_radius(px(l(size * 0.15))),
                    ]),
            );
        }

        let mut lines: Vec<Line> = Vec::new();
        let mut dots: Vec<(f32, f32, f32)> = Vec::new();

        if let Phase::Aim = self.phase {
            let (ax, ay) = (l(self.anchor.0), l(self.anchor.1));
            let (bx, by) = self.body_center();
            let (bx, by) = (l(bx), l(by));
            let (pull_x, pull_y) = self.pull();
            let tension = ((pull_x * pull_x + pull_y * pull_y).sqrt() / (MAX_PULL * sf)).min(1.0);
            let wood = hsla(0.07, 0.55, 0.30, 0.95);
            // Fork: handle and two arms.
            lines.push(Line {
                from: (ax, ay + 8.),
                to: (ax, ay + 60.),
                width: 7.,
                color: wood,
            });
            lines.push(Line {
                from: (ax, ay + 10.),
                to: (ax - 20., ay - 14.),
                width: 6.,
                color: wood,
            });
            lines.push(Line {
                from: (ax, ay + 10.),
                to: (ax + 20., ay - 14.),
                width: 6.,
                color: wood,
            });
            // Rubber bands, thinner and redder as they stretch.
            let band = hsla(0.02 - 0.02 * tension, 0.65 + 0.3 * tension, 0.45, 0.95);
            let width = 5.0 - 2.5 * tension;
            lines.push(Line {
                from: (ax - 20., ay - 14.),
                to: (bx, by),
                width,
                color: band,
            });
            lines.push(Line {
                from: (ax + 20., ay - 14.),
                to: (bx, by),
                width,
                color: band,
            });

            // Trajectory preview: where it would go, ignoring bounces. One dot
            // every DOT_SPACING logical px along the path, fading out.
            const DOT_SPACING: f32 = 26.0;
            let dot_count: usize = if show_trajectory { 40 } else { 0 };
            let (mut x, mut y) = self.body_center();
            let (vx, mut vy) = self.launch_velocity();
            let g = GRAVITY * sf;
            let dt = 0.002;
            let mut travelled = 0.0;
            for _ in 0..(if dot_count == 0 { 0 } else { 2000 }) {
                vy += g * dt;
                x += vx * dt;
                y += vy * dt;
                travelled += (vx * vx + vy * vy).sqrt() * dt;
                if x < 0. || y < 0. || x > self.area.w as f32 || y > self.area.h as f32 {
                    break;
                }
                if travelled >= DOT_SPACING * sf {
                    travelled = 0.0;
                    let fade = 1.0 - dots.len() as f32 / dot_count as f32;
                    dots.push((l(x), l(y), fade));
                    if dots.len() == dot_count {
                        break;
                    }
                }
            }
        }

        // Spark streaks.
        for s in &self.sparks {
            let t = (now.duration_since(s.born).as_secs_f32() / s.life).clamp(0., 1.);
            lines.push(Line {
                from: (l(s.x), l(s.y)),
                to: (l(s.x - s.vx * 0.022), l(s.y - s.vy * 0.022)),
                width: 2.2 * (1.0 - t) + 0.6,
                color: hsla(0.10 + 0.04 * t, 1.0, 0.62 - 0.2 * t, 1.0 - t),
            });
        }

        let back_lines: Vec<Line> = if let Phase::Aim = self.phase {
            lines.drain(..5).collect()
        } else {
            Vec::new()
        };

        root = root.child(paint_lines(back_lines));

        for (x, y, fade) in dots {
            root = root.child(
                div()
                    .absolute()
                    .left(px(x - 3.))
                    .top(px(y - 3.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(hsla(0.0, 0.0, 1.0, 0.75 * fade))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), hsla(0.0, 0.0, 0.0, 0.35 * fade))
                            .blur_radius(px(3.)),
                    ]),
            );
        }

        // The pet itself.
        let (r, c) = self.face();
        let frame = self.pet.frame(r, c);
        root = root.child(
            img(frame.image.clone())
                .absolute()
                .left(px(l(self.pos.0)))
                .top(px(l(self.pos.1)))
                .w(px(l(self.win.0)))
                .h(px(l(self.win.1))),
        );

        root = root.child(paint_lines(lines));

        // Glowing spark heads.
        for s in &self.sparks {
            let t = (now.duration_since(s.born).as_secs_f32() / s.life).clamp(0., 1.);
            let size = 5.0 * (1.0 - t) + 2.0;
            root = root.child(
                div()
                    .absolute()
                    .left(px(l(s.x) - size / 2.))
                    .top(px(l(s.y) - size / 2.))
                    .size(px(size))
                    .rounded_full()
                    .bg(hsla(0.14, 1.0, 0.85, 1.0 - t))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), hsla(0.09, 1.0, 0.55, 0.9 * (1.0 - t)))
                            .blur_radius(px(8.))
                            .spread_radius(px(1.)),
                    ]),
            );
        }

        // Shock rings at hard impacts.
        for ring in &self.rings {
            let t = (now.duration_since(ring.born).as_secs_f32() / 0.45).clamp(0., 1.);
            let size = (12. + 90. * ring.strength * t) * 1.0;
            root = root.child(
                div()
                    .absolute()
                    .left(px(l(ring.x) - size / 2.))
                    .top(px(l(ring.y) - size / 2.))
                    .size(px(size))
                    .rounded_full()
                    .border(px(3.0 * (1.0 - t) + 0.5))
                    .border_color(hsla(0.11, 1.0, 0.7, 0.9 * (1.0 - t)))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), hsla(0.09, 1.0, 0.6, 0.6 * (1.0 - t)))
                            .blur_radius(px(12.)),
                    ]),
            );
        }
        root
    }
}

fn paint_lines(lines: Vec<Line>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for line in lines {
                let mut b = PathBuilder::stroke(px(line.width));
                b.move_to(bounds.origin + point(px(line.from.0), px(line.from.1)));
                b.line_to(bounds.origin + point(px(line.to.0), px(line.to.1)));
                if let Ok(path) = b.build() {
                    window.paint_path(path, line.color);
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
