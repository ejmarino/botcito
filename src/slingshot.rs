//! Slingshot mode: hold the configured keys, press the pet, pull back and let go.
//!
//! While it lasts, a transparent click-through overlay covers the monitors the pet
//! may cross (all of them, or its own; see `monitors::Travel`). gpui draws everything there: the fork and rubber band, a dotted
//! trajectory preview, the pet in flight, a smoke trail, sparks and shock rings
//! when it slams into the screen edges. The small pet window is hidden meanwhile
//! and gets the final position back when the pet comes to rest.
//!
//! All physics run in physical pixels relative to the overlay's top-left corner;
//! tunables are expressed in logical pixels and multiplied by the scale factor.

use crate::app::AppState;
use crate::flight::{Craft, Flyer, Hit};
use crate::monitors::{Area, Axis, PetShape, Travel};
use crate::pet::Pet;
use crate::platform::{self, Handle, Rect};
use crate::recipes::Action;
use gpui::{
    App, BoxShadow, Context, Hsla, IntoElement, ParentElement, PathBuilder, Render, Styled, Task,
    Window, canvas, div, hsla, img, point, px,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Longest pull, logical px.
const MAX_PULL: f32 = 260.0;
/// Spring constant: launch speed = pull * sqrt(STIFFNESS / mass).
const STIFFNESS: f32 = 170.0;
/// Logical px/s².
const GRAVITY: f32 = 2600.0;
/// Impact speed (logical px/s) above which the edges throw sparks.
const SPARK_SPEED: f32 = 1300.0;
/// Speed (logical px/s) above which the pet leaves a smoke trail.
const SMOKE_SPEED: f32 = 260.0;
/// Solid-pixel area of Otto's idle frame: Otto at 100% has mass 1.
const REFERENCE_AREA: f32 = 14658.0;
/// Pulls shorter than this (logical px) cancel the shot.
const MIN_PULL: f32 = 12.0;
/// Safety net: never keep the overlay longer than this.
const MAX_FLIGHT: Duration = Duration::from_secs(15);

pub use crate::overlay::Outcome;

pub struct Launch {
    pub pet: Rc<Pet>,
    pub pet_handle: Handle,
    /// Pet window rectangle at the moment of the press (screen, physical px).
    pub pet_rect: Rect,
    /// Cursor at the moment of the press (screen, physical px).
    pub anchor: (i32, i32),
    /// Debug builds: pull by this much (logical px) and let go by itself.
    #[cfg(debug_assertions)]
    pub auto_pull: Option<(f32, f32)>,
}

/// Opens the overlay and starts aiming.
pub fn start(launch: Launch, cx: &mut App) {
    let state = cx.global::<AppState>();
    let shape = state.pet_shape();
    let range = state.config.slingshot_range;
    let travel = state.layout.travel(range, shape.body_at(launch.pet_rect));
    crate::overlay::open(travel.overlay, cx, move |window, cx| {
        SlingshotView::new(launch, shape, travel, window, cx)
    });
}

/// Moves the flying pet for `dt` seconds at display scale `sf`. Returns the
/// hits and whether it is on a floor.
fn fly(f: &mut Flyer, area: &Area, sf: f32, dt: f32) -> ([Option<Hit>; 2], bool) {
    f.vel.1 += GRAVITY * sf * dt;
    let drag = (1.0 - 0.12 * dt).max(0.0);
    f.vel.0 *= drag;
    f.vel.1 *= drag;
    let hits = f.advance(area, sf, dt);
    let on_floor =
        hits[1].is_some_and(|h| h.n.1 < 0.) || area.slide(f.body, Axis::Y, 0.5).1.is_some();
    if on_floor {
        // Ground friction.
        f.vel.0 *= (1.0 - 3.0 * dt).max(0.0);
    }
    (hits, on_floor)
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
    catcher: crate::overlay::Catcher,
    /// Screen rectangle of the overlay.
    area: Rect,
    /// The pet: where it is, its size and speed, and where it may fly.
    craft: Craft,
    /// Monitor change the overlay was opened after.
    layout_gen: u64,
    start: (f32, f32),
    anchor: (f32, f32),
    mass: f32,
    phase: Phase,
    /// When aiming started (the waving loop is timed from here).
    aim_started: Instant,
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
    #[cfg(debug_assertions)]
    auto_pull: Option<(f32, f32)>,
    #[cfg(debug_assertions)]
    frames: Vec<Instant>,
    _ticker: Task<()>,
}

fn rand_range(lo: f32, hi: f32) -> f32 {
    lo + fastrand::f32() * (hi - lo)
}

impl SlingshotView {
    fn new(
        launch: Launch,
        shape: PetShape,
        travel: Travel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let area = travel.overlay;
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
        let layout_gen = cx.global::<AppState>().layout_gen;
        let scale = shape.size;
        let mass = (launch.pet.area as f32 * scale * scale / REFERENCE_AREA).clamp(0.15, 6.0);
        let start = ((r.x - area.x) as f32, (r.y - area.y) as f32);
        let now = Instant::now();
        Self {
            pet: launch.pet,
            pet_handle: launch.pet_handle,
            pet_hidden: false,
            catcher: crate::overlay::Catcher::new(window),
            area,
            craft: Craft::new(travel, shape, r, window.scale_factor()),
            layout_gen,
            start,
            anchor: (
                (launch.anchor.0 - area.x) as f32,
                (launch.anchor.1 - area.y) as f32,
            ),
            mass,
            phase: Phase::Aim,
            aim_started: now,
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
            #[cfg(debug_assertions)]
            auto_pull: launch.auto_pull,
            #[cfg(debug_assertions)]
            frames: Vec::new(),
            _ticker: ticker,
        }
    }

    /// The pet about to fly from where it was pulled to.
    fn launched(&self) -> Flyer {
        Flyer {
            vel: self.launch_velocity(),
            ..self.craft.free_flyer()
        }
    }

    /// While the pet is airborne (or knocked out), a new press on it grabs it.
    /// The overlay only stops letting clicks through while the cursor is over the
    /// pet, so that press is not delivered to the window underneath.
    fn try_catch(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let b = self.craft.body_at(self.craft.pos);
        let body = (b.l, b.t, b.r, b.b);
        if let Some(cursor) = self.catcher.check(self.area, body, 8. * self.craft.sf) {
            let (x, y) = self.craft.screen_pos();
            self.finish(Outcome::Caught { x, y, cursor }, window, cx);
            return true;
        }
        false
    }

    fn pull(&self) -> (f32, f32) {
        (
            self.craft.pos.0 - self.start.0,
            self.craft.pos.1 - self.start.1,
        )
    }

    fn launch_velocity(&self) -> (f32, f32) {
        let k = (STIFFNESS / self.mass).sqrt();
        let (px_, py_) = self.pull();
        (-px_ * k, -py_ * k)
    }

    /// Returns false once the overlay is gone.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.finished {
            return false;
        }
        if cx.global::<AppState>().layout_gen != self.layout_gen {
            self.finish(Outcome::Interrupted, window, cx);
            return false;
        }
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
                let max = MAX_PULL * self.craft.sf;
                if len > max {
                    dx *= max / len;
                    dy *= max / len;
                }
                let mut released = !platform::primary_button_down();
                #[cfg(debug_assertions)]
                if let Some((px_, py_)) = self.auto_pull {
                    (dx, dy) = (px_ * self.craft.sf, py_ * self.craft.sf);
                    released = self.aim_started.elapsed() > Duration::from_millis(400);
                }
                self.craft.pos = (self.start.0 + dx, self.start.1 + dy);
                if released {
                    // Released the mouse: launch (checked before the keys, since people
                    // often let go of both at almost the same time).
                    if dx.hypot(dy) < MIN_PULL * self.craft.sf {
                        self.finish(Outcome::Cancelled, window, cx);
                        return false;
                    }
                    self.craft.follow(self.launched());
                    self.release_pos = self.craft.pos;
                    self.phase = Phase::Flight;
                    self.facing_right = self.craft.vel.0 >= 0.;
                    self.launched_at = now;
                } else if !self.automatic() {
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
                    let (x, y) = self.craft.screen_pos();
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

    /// Debug builds: this shot was started by `BOTCITO_THROW`.
    fn automatic(&self) -> bool {
        #[cfg(debug_assertions)]
        return self.auto_pull.is_some();
        #[cfg(not(debug_assertions))]
        false
    }

    fn step(&mut self, dt: f32, now: Instant) {
        let mut flyer = self.craft.flyer();
        let (hits, on_floor) = fly(&mut flyer, &self.craft.travel.area, self.craft.sf, dt);
        for hit in hits.into_iter().flatten() {
            self.impact(hit.speed, hit.at, hit.n, now);
        }
        self.craft.follow(flyer);
        if on_floor {
            let resting = self.craft.vel.1 == 0. && self.craft.vel.0.abs() < 30. * self.craft.sf;
            match (resting, self.settling_since) {
                (true, None) => self.settling_since = Some(now),
                (true, Some(t)) if now.duration_since(t) > Duration::from_millis(250) => {
                    self.craft.vel = (0., 0.);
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
        let sf = self.craft.sf;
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
        let sf = self.craft.sf;
        // Hysteresis so a near-vertical flight does not flicker left/right.
        if self.craft.vel.0 > 40. * sf {
            self.facing_right = true;
        } else if self.craft.vel.0 < -40. * sf {
            self.facing_right = false;
        }
        let speed =
            (self.craft.vel.0 * self.craft.vel.0 + self.craft.vel.1 * self.craft.vel.1).sqrt();
        let mut fps = (speed / (120. * sf)).clamp(6., 24.);
        let limit = cx.global::<AppState>().config.drag_max_fps;
        if limit > 0 {
            fps = fps.min(limit as f32);
        }
        self.flail_phase += fps * dt;
    }

    fn emit_smoke(&mut self, now: Instant) {
        let speed =
            (self.craft.vel.0 * self.craft.vel.0 + self.craft.vel.1 * self.craft.vel.1).sqrt();
        if speed < SMOKE_SPEED * self.craft.sf
            || now.duration_since(self.last_smoke) < Duration::from_millis(14)
        {
            return;
        }
        self.last_smoke = now;
        let (cx_, cy_) = self.craft.center();
        let sf = self.craft.sf;
        // Emit a bit behind the pet, against the direction of travel.
        let back = (-self.craft.vel.0 / speed, -self.craft.vel.1 / speed);
        let behind = (self.craft.body.2 - self.craft.body.0) * 0.3;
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
        let sf = self.craft.sf;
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
        #[cfg(debug_assertions)]
        if self.auto_pull.is_some() {
            self.report_frames();
        }
        crate::overlay::finish(outcome, window, cx);
    }

    /// Debug builds: time between drawn frames of an automatic shot.
    #[cfg(debug_assertions)]
    fn report_frames(&self) {
        let mut ms: Vec<f32> = self
            .frames
            .windows(2)
            .map(|w| (w[1] - w[0]).as_secs_f32() * 1000.)
            .collect();
        ms.sort_unstable_by(f32::total_cmp);
        if ms.is_empty() {
            return;
        }
        let mean = ms.iter().sum::<f32>() / ms.len() as f32;
        let at = |q: f32| ms[((ms.len() - 1) as f32 * q) as usize];
        eprintln!(
            "botcito: throw over {}x{}: {} frames, {:.1} fps, ms mean {mean:.1} p50 {:.1} p95 {:.1} max {:.1}",
            self.area.w,
            self.area.h,
            ms.len(),
            1000. / mean,
            at(0.5),
            at(0.95),
            at(1.),
        );
    }

    /// Pet frame for the current phase.
    fn face(&self) -> (usize, usize) {
        let recipes = &self.pet.recipes;
        match self.phase {
            // Being pulled back (default: waving, eyes open).
            Phase::Aim => {
                let r = recipes.get(Action::SlingshotAim);
                (r.row, r.frame(self.aim_started.elapsed(), None).0)
            }
            // Flying: face the direction of travel, flailing arms and legs
            // (default: the running rows), faster the faster it goes.
            Phase::Flight if self.settling_since.is_none() => {
                let r = recipes.get(if self.facing_right {
                    Action::SlingshotFlightRight
                } else {
                    Action::SlingshotFlightLeft
                });
                (r.row, r.cycle(self.flail_phase as usize))
            }
            // Knocked out on the floor (default: failed col 5, held).
            Phase::Landed(since) => {
                let r = recipes.get(Action::SlingshotLanded);
                (r.row, r.frame(since.elapsed(), None).0)
            }
            _ => {
                let r = recipes.get(Action::SlingshotLanded);
                (r.row, r.frame(Duration::ZERO, None).0)
            }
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
        #[cfg(debug_assertions)]
        self.frames.push(Instant::now());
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
            let (bx, by) = self.craft.center();
            let (bx, by) = (l(bx), l(by));
            let (pull_x, pull_y) = self.pull();
            let tension =
                ((pull_x * pull_x + pull_y * pull_y).sqrt() / (MAX_PULL * self.craft.sf)).min(1.0);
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

            // Trajectory preview: the real flight up to the first hit. One dot
            // every DOT_SPACING logical px along the path, fading out.
            const DOT_SPACING: f32 = 26.0;
            const DOTS: usize = 40;
            let mut flyer = self.launched();
            let mut travelled = 0.0;
            for _ in 0..(if show_trajectory { 1000 } else { 0 }) {
                let from = flyer.body.center();
                let (hits, _) = fly(&mut flyer, &self.craft.travel.area, self.craft.sf, 0.004);
                let (x, y) = flyer.body.center();
                travelled += (x - from.0).hypot(y - from.1);
                if hits.iter().any(Option::is_some) {
                    break;
                }
                if travelled >= DOT_SPACING * sf {
                    travelled = 0.0;
                    let fade = 1.0 - dots.len() as f32 / DOTS as f32;
                    dots.push((l(x), l(y), fade));
                    if dots.len() == DOTS {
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
                .left(px(l(self.craft.pos.0)))
                .top(px(l(self.craft.pos.1)))
                .w(px(l(self.craft.win.0)))
                .h(px(l(self.craft.win.1))),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FlightRange;
    use crate::monitors::Extent;
    use crate::monitors::tests::owner;

    const WALL_BOUNCE: f32 = 0.6;
    const FLOOR_BOUNCE: f32 = 0.42;

    /// The walls of one monitor as they were coded before `Area`.
    fn old_step(pos: &mut (f32, f32), vel: &mut (f32, f32), size: f32, wh: (f32, f32), dt: f32) {
        vel.1 += GRAVITY * dt;
        let drag = (1.0 - 0.12 * dt).max(0.0);
        vel.0 *= drag;
        vel.1 *= drag;
        pos.0 += vel.0 * dt;
        pos.1 += vel.1 * dt;
        if pos.0 < 0. {
            pos.0 = 0.;
            if vel.0 < 0. {
                vel.0 = -vel.0 * WALL_BOUNCE;
            }
        }
        if pos.0 + size > wh.0 {
            pos.0 = wh.0 - size;
            if vel.0 > 0. {
                vel.0 = -vel.0 * WALL_BOUNCE;
            }
        }
        if pos.1 < 0. {
            pos.1 = 0.;
            if vel.1 < 0. {
                vel.1 = -vel.1 * WALL_BOUNCE;
            }
        }
        let on_floor = pos.1 + size >= wh.1 - 0.5;
        if pos.1 + size > wh.1 {
            pos.1 = wh.1 - size;
            if vel.1 > 0. {
                vel.1 = -vel.1 * FLOOR_BOUNCE;
                if vel.1.abs() < 140. {
                    vel.1 = 0.;
                }
            }
        }
        if on_floor {
            vel.0 *= (1.0 - 3.0 * dt).max(0.0);
        }
    }

    #[test]
    fn staying_on_the_monitor_flies_like_before() {
        let size = 100.;
        let start = Extent::new(700., 600., 700. + size, 600. + size);
        let travel = owner().travel(FlightRange::Monitor, start);
        for v in [
            (900., -1500.),
            (-4000., -300.),
            (6000., 2500.),
            (30., -5200.),
        ] {
            let mut new = Flyer {
                body: start,
                vel: v,
            };
            let (mut pos, mut vel) = ((700., 600.), v);
            for i in 0..1500 {
                fly(&mut new, &travel.area, 1.0, 0.004);
                old_step(&mut pos, &mut vel, size, (1920., 1032.), 0.004);
                let d = (new.body.l - pos.0).hypot(new.body.t - pos.1);
                assert!(d < 1., "{v:?}, step {i}: {:?} {pos:?}", new.body);
            }
        }
    }

    #[test]
    fn a_throw_to_the_right_crosses_and_lands_on_the_lower_floor() {
        // "All monitors" coordinates: the overlay starts at y = -615.
        let start = Extent::new(1500., 1400., 1600., 1500.);
        let fly = |range| {
            let from = start.moved(0., if range == FlightRange::All { 0. } else { -615. });
            let screen = start.moved(0., -615.);
            let travel = owner().travel(range, screen);
            let mut f = Flyer {
                body: from,
                vel: (1200., -900.),
            };
            for _ in 0..3000 {
                fly(&mut f, &travel.area, 1.0, 0.004);
                assert!(travel.area.contains(f.body));
            }
            f.body
                .moved(travel.overlay.x as f32, travel.overlay.y as f32)
        };
        let end = fly(FlightRange::All);
        assert!(end.l > 1920., "{end:?}");
        assert!((end.b - 1257.).abs() < 1., "{end:?}");
        let end = fly(FlightRange::Monitor);
        assert!(end.r <= 1920.5, "{end:?}");
        assert!((end.b - 1032.).abs() < 1., "{end:?}");
    }
}
