//! "Catch me if you can" (called "stalked" in the code): press the pet with the
//! mode's keys held and it runs away from the mouse.
//!
//! It takes off upwards, and then floats with inertia and no gravity. Inside its
//! safe distance it moves away from the cursor, faster the closer the cursor
//! gets (exponentially), and solid edges push it back so it curves along them
//! instead of getting stuck. Beyond that distance it slows down. Where it can go
//! and how it bounces is the same as for a thrown pet (`flight.rs`).
//!
//! What pushes it is a choice: short jets of gas, like a satellite's, with
//! drifting in between, or a continuous push drawn as a flame or as bubbles.
//! The mode ends when the pet has calmly come to a stop, or when the user
//! manages to grab it.
//!
//! The rules are in [`Escape`], which needs no window; [`StalkedView`] draws it
//! in an overlay (see `overlay.rs`).

use crate::app::AppState;
use crate::config::Thruster;
use crate::flight::Craft;
use crate::monitors::{Axis, PetShape, Travel};
use crate::overlay::{self, Catcher, Outcome, smoke_puff};
use crate::pet::Pet;
use crate::platform::{self, Rect};
use crate::recipes::Action;
use gpui::{
    App, BoxShadow, Context, IntoElement, ParentElement, Render, Styled, Task, Window, div, hsla,
    img, px,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Safe distance from the cursor, as a fraction of the width of the work area
/// of the monitor the pet is on.
const SAFE_FRACTION: f32 = 0.20;
/// Distance at which a solid edge starts to push back, same unit. On its own,
/// so that a long safe distance does not fill a narrow monitor with edges.
const EDGE_FRACTION: f32 = 0.09;
/// The jump away from the click: speed upwards (logical px/s) and for how long.
const TAKEOFF_SPEED: f32 = 1300.0;
const TAKEOFF_FOR: f32 = 0.2;
/// Top escape speed at 100% (logical px/s), reached with the cursor on the pet.
const MAX_SPEED: f32 = 3200.0;
/// Acceleration of the continuous push (logical px/s² at 100%).
const ESCAPE_ACCEL: f32 = 26000.0;
/// Gentle braking once safe, with the continuous push (logical px/s²).
const BRAKE_ACCEL: f32 = 350.0;
/// Acceleration of a gas jet (logical px/s² at 100%).
const JET_ACCEL: f32 = 16000.0;
/// Shortest and longest jet, seconds.
const JET_TIME: (f32, f32) = (0.04, 0.14);
/// Pause after a jet: with the cursor on the pet, and at the safe distance.
const JET_PAUSE: (f32, f32) = (0.05, 0.13);
/// Part of the wanted change of speed that one jet makes, so that reaching it
/// takes a few.
const JET_PART: f32 = 0.6;
/// Once safe: length of the braking jets, pause after each, and the part of
/// the speed each one takes off.
const BRAKE_JET: f32 = 0.06;
const BRAKE_PAUSE: f32 = 0.22;
const BRAKE_PART: f32 = 0.5;
/// Steepness of the exponential speed-vs-distance curve.
const EXP_STEEPNESS: f32 = 3.0;
/// Below this speed (logical px/s) the pet counts as stopped.
const STILL: f32 = 12.0;
/// Clicks right after activation are ignored for this long, so an extra click
/// does not grab it straight away.
const GRAB_GRACE: Duration = Duration::from_secs(1);
/// Stopped for this long (and safe) = mode over.
const CALM_FOR: Duration = Duration::from_millis(800);

pub struct Start {
    pub pet: Rc<Pet>,
    pub pet_handle: platform::Handle,
    /// Pet window rectangle (screen, physical px).
    pub pet_rect: Rect,
    /// Debug builds: pretend the mouse stays at this offset from the pet.
    #[cfg(debug_assertions)]
    pub fake_mouse: Option<(f32, f32)>,
}

pub fn start(start: Start, cx: &mut App) {
    let state = cx.global::<AppState>();
    let shape = state.pet_shape();
    let travel = state
        .layout
        .travel(state.config.slingshot_range, shape.body_at(start.pet_rect));
    overlay::open(travel.overlay, cx, move |window, cx| {
        StalkedView::new(start, shape, travel, window, cx)
    });
}

fn len(v: (f32, f32)) -> f32 {
    v.0.hypot(v.1)
}

/// The gas jet: firing with some acceleration, or pausing.
#[derive(Debug, Clone, Copy)]
enum Jet {
    Firing {
        left: f32,
        accel: (f32, f32),
        pause: f32,
    },
    Paused {
        left: f32,
    },
}

/// The running pet: forces and movement, without anything to draw.
struct Escape {
    craft: Craft,
    propulsion: Thruster,
    /// Seconds of take-off left.
    takeoff: f32,
    jet: Jet,
    /// Current push (physical px/s²) and its strength 0..1, for the effects.
    thrust: (f32, f32),
    intensity: f32,
    /// The cursor is beyond the safe distance.
    safe: bool,
    /// Side it slips to while trapped between the mouse and an edge (±1).
    slip: Option<f32>,
    /// Width of the work area under the pet.
    work_w: f32,
}

impl Escape {
    fn new(mut craft: Craft, propulsion: Thruster) -> Self {
        // It may rest over the taskbar or partly off the screen.
        craft.follow(craft.free_flyer());
        Self {
            work_w: craft.travel.overlay.w as f32,
            craft,
            propulsion,
            takeoff: TAKEOFF_FOR,
            jet: Jet::Paused { left: 0. },
            thrust: (0., 0.),
            intensity: 0.,
            safe: false,
            slip: None,
        }
    }

    /// Where the pet wants to go and how urgently (0..1), or `None` when the
    /// cursor (overlay px) is far enough.
    fn wanted(&mut self, cursor: (f32, f32), speed_mult: f32) -> Option<((f32, f32), f32)> {
        let safe = SAFE_FRACTION * self.work_w;
        let c = self.craft.center();
        let d = (c.0 - cursor.0, c.1 - cursor.1);
        let dist = len(d);
        if dist >= safe {
            self.slip = None;
            return None;
        }
        // Away from the cursor...
        let away = if dist > 0.5 {
            (d.0 / dist, d.1 / dist)
        } else {
            let a = fastrand::f32() * std::f32::consts::TAU;
            (a.cos(), a.sin())
        };
        // ...bent by the solid edges, which repel it the closer it gets.
        let margin = EDGE_FRACTION * self.work_w;
        let body = self.craft.body_at(self.craft.pos);
        let mut edges = (0f32, 0f32);
        for (axis, side) in [(Axis::X, -1.), (Axis::X, 1.), (Axis::Y, -1.), (Axis::Y, 1.)] {
            let gap = self.craft.travel.area.gap(body, axis, side * margin);
            if gap < margin {
                let k = (1.0 - gap / margin).powi(2) * 2.2 * -side;
                match axis {
                    Axis::X => edges.0 += k,
                    Axis::Y => edges.1 += k,
                }
            }
        }
        let mut dir = (away.0 + edges.0, away.1 + edges.1);
        // Between the mouse and an edge both can cancel out and leave the pet
        // trapped: slip out sideways, always to the same side until it is safe.
        let trapped = -(edges.0 * away.0 + edges.1 * away.1);
        if trapped > 0. {
            let side = (-away.1, away.0);
            let sign = *self
                .slip
                .get_or_insert(if edges.0 * side.0 + edges.1 * side.1 < 0. {
                    -1.
                } else {
                    1.
                });
            dir.0 += side.0 * sign * trapped;
            dir.1 += side.1 * sign * trapped;
        }
        let dl = len(dir).max(0.01);
        let dir = (dir.0 / dl, dir.1 / dl);
        // Exponential urgency: ~0 at the edge of the safe radius, max at the centre.
        let closeness = 1.0 - dist / safe;
        let urgency = ((EXP_STEEPNESS * closeness).exp() - 1.0) / (EXP_STEEPNESS.exp() - 1.0);
        let target = MAX_SPEED * self.craft.sf * speed_mult * urgency.max(0.08);
        Some(((dir.0 * target, dir.1 * target), urgency))
    }

    /// Advances `dt` seconds with the cursor at `cursor` (overlay px).
    fn step(&mut self, dt: f32, cursor: (f32, f32), speed_mult: f32) {
        let sf = self.craft.sf;
        if let Some(w) = self.craft.travel.work_width_at(self.craft.center()) {
            self.work_w = w;
        }
        let wanted = self.wanted(cursor, speed_mult);
        self.safe = wanted.is_none();
        let mut flyer = self.craft.flyer();
        if self.takeoff > 0. {
            self.takeoff -= dt;
            flyer.vel = (0., -TAKEOFF_SPEED * sf);
            self.thrust = (0., -JET_ACCEL * sf);
            self.intensity = 1.0;
        } else {
            let (accel, full) = match self.propulsion {
                Thruster::Gas => (
                    self.jet(dt, wanted, flyer.vel, speed_mult),
                    JET_ACCEL * sf * speed_mult,
                ),
                Thruster::Fire | Thruster::Bubbles => {
                    let max = ESCAPE_ACCEL * sf * speed_mult;
                    (self.push(dt, wanted, flyer.vel, max), max)
                }
            };
            self.thrust = accel;
            self.intensity = (len(accel) / full).clamp(0., 1.);
            flyer.vel.0 += accel.0 * dt;
            flyer.vel.1 += accel.1 * dt;
        }
        let hits = flyer.advance(&self.craft.travel.area, sf, dt);
        if hits.iter().any(Option::is_some) {
            // No room to take off: the bounce decides from here.
            self.takeoff = 0.;
        }
        self.craft.follow(flyer);
    }

    /// The continuous push.
    fn push(
        &self,
        dt: f32,
        wanted: Option<((f32, f32), f32)>,
        vel: (f32, f32),
        max: f32,
    ) -> (f32, f32) {
        if let Some((want, _)) = wanted {
            let accel = ((want.0 - vel.0) * 14., (want.1 - vel.1) * 14.);
            let a = len(accel);
            if a > max {
                return (accel.0 * max / a, accel.1 * max / a);
            }
            return accel;
        }
        // Safe: brake slowly and calmly.
        let v = len(vel);
        if v <= 0. {
            return (0., 0.);
        }
        let a = (BRAKE_ACCEL * self.craft.sf).min(v / dt);
        (-vel.0 / v * a, -vel.1 / v * a)
    }

    /// The gas jets: fires or pauses, and when a pause is over decides the next.
    fn jet(
        &mut self,
        dt: f32,
        wanted: Option<((f32, f32), f32)>,
        vel: (f32, f32),
        speed_mult: f32,
    ) -> (f32, f32) {
        match &mut self.jet {
            Jet::Firing { left, accel, pause } => {
                *left -= dt;
                let accel = *accel;
                if *left <= 0. {
                    self.jet = Jet::Paused { left: *pause };
                }
                return accel;
            }
            Jet::Paused { left } => {
                *left -= dt;
                if *left > 0. {
                    return (0., 0.);
                }
            }
        }
        let sf = self.craft.sf;
        let (change, time, pause) = match wanted {
            Some((want, urgency)) => {
                let change = ((want.0 - vel.0) * JET_PART, (want.1 - vel.1) * JET_PART);
                let time = len(change) / (JET_ACCEL * sf * speed_mult);
                (
                    change,
                    time.clamp(JET_TIME.0, JET_TIME.1),
                    JET_PAUSE.1 + (JET_PAUSE.0 - JET_PAUSE.1) * urgency,
                )
            }
            None => {
                // The last jet stops it for good.
                let part = if len(vel) < 60. * sf { 1. } else { BRAKE_PART };
                ((-vel.0 * part, -vel.1 * part), BRAKE_JET, BRAKE_PAUSE)
            }
        };
        let c = len(change);
        if c < 1. {
            self.jet = Jet::Paused { left: pause };
            return (0., 0.);
        }
        let a = (c / time).min(JET_ACCEL * sf * speed_mult);
        let accel = (change.0 / c * a, change.1 / c * a);
        self.jet = Jet::Firing {
            left: time - dt,
            accel,
            pause,
        };
        accel
    }

    /// Stopped, with the cursor far enough.
    fn calm(&self) -> bool {
        self.takeoff <= 0. && self.safe && len(self.craft.vel) < STILL * self.craft.sf
    }
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    born: Instant,
    life: f32,
    /// Random phase for bubble wobble.
    seed: f32,
}

pub struct StalkedView {
    pet: Rc<Pet>,
    pet_handle: platform::Handle,
    pet_hidden: bool,
    escape: Escape,
    /// Screen rectangle of the overlay.
    area: Rect,
    /// Monitor change the overlay was opened after.
    layout_gen: u64,
    started: Instant,
    calm_since: Option<Instant>,
    facing_right: bool,
    run_phase: f32,
    last_tick: Instant,
    last_emit: Instant,
    particles: Vec<Particle>,
    catcher: Catcher,
    finished: bool,
    #[cfg(debug_assertions)]
    fake_mouse: Option<(f32, f32)>,
    _ticker: Task<()>,
}

fn rand_range(lo: f32, hi: f32) -> f32 {
    lo + fastrand::f32() * (hi - lo)
}

impl StalkedView {
    fn new(
        start: Start,
        shape: PetShape,
        travel: Travel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let ticker = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                match this.update_in(cx, |this, window, cx| this.tick(window, cx)) {
                    Ok(true) => {}
                    _ => break,
                }
            }
        });
        let now = Instant::now();
        let state = cx.global::<AppState>();
        let area = travel.overlay;
        let craft = Craft::new(travel, shape, start.pet_rect, window.scale_factor());
        Self {
            pet_handle: start.pet_handle,
            pet: start.pet,
            pet_hidden: false,
            escape: Escape::new(craft, state.config.catch_propulsion),
            area,
            layout_gen: state.layout_gen,
            started: now,
            calm_since: None,
            facing_right: true,
            run_phase: 0.,
            last_tick: now,
            last_emit: now,
            particles: Vec::new(),
            catcher: Catcher::new(window),
            finished: false,
            #[cfg(debug_assertions)]
            fake_mouse: start.fake_mouse,
            _ticker: ticker,
        }
    }

    /// The cursor in overlay px.
    fn cursor(&self) -> (f32, f32) {
        #[cfg(debug_assertions)]
        if let Some((dx, dy)) = self.fake_mouse {
            let c = self.escape.craft.center();
            return if self.started.elapsed() < Duration::from_secs(3) {
                (c.0 + dx, c.1 + dy)
            } else {
                (-1e6, -1e6)
            };
        }
        let (x, y) = platform::cursor_pos();
        ((x - self.area.x) as f32, (y - self.area.y) as f32)
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.finished {
            return false;
        }
        if cx.global::<AppState>().layout_gen != self.layout_gen {
            self.finished = true;
            overlay::finish(Outcome::Interrupted, window, cx);
            return false;
        }
        if !self.pet_hidden {
            platform::set_visible(self.pet_handle, false);
            self.pet_hidden = true;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.05);
        self.last_tick = now;

        // Grabbed?
        let craft = &self.escape.craft;
        let b = craft.body_at(craft.pos);
        let body = (b.l, b.t, b.r, b.b);
        let pad = 4. * craft.sf;
        let can_grab = now.duration_since(self.started) >= GRAB_GRACE;
        if let Some(cursor) = self.catcher.check_if(can_grab, self.area, body, pad) {
            let (x, y) = self.escape.craft.screen_pos();
            self.finished = true;
            overlay::finish(Outcome::Caught { x, y, cursor }, window, cx);
            return false;
        }

        let cfg = &cx.global::<AppState>().config;
        let speed_mult = cfg.stalked_speed as f32 / 100.;
        let fps_limit = cfg.drag_max_fps;
        let effect = self.escape.propulsion;
        let cursor = self.cursor();
        let steps = (dt / 0.004).ceil().max(1.0) as usize;
        for _ in 0..steps {
            self.escape.step(dt / steps as f32, cursor, speed_mult);
        }

        // Pose: run cycle facing the direction of travel when moving fast.
        let (vel, sf) = (self.escape.craft.vel, self.escape.craft.sf);
        if vel.0 > 60. * sf {
            self.facing_right = true;
        } else if vel.0 < -60. * sf {
            self.facing_right = false;
        }
        let mut fps = (len(vel) / (110. * sf)).clamp(4., 22.);
        if fps_limit > 0 {
            fps = fps.min(fps_limit as f32);
        }
        self.run_phase += fps * dt;

        self.emit(effect, now);
        self.update_particles(effect, dt, now);

        // Over when it has calmly stopped away from the cursor.
        match (self.escape.calm(), self.calm_since) {
            (true, None) => self.calm_since = Some(now),
            (true, Some(t)) if now.duration_since(t) > CALM_FOR && self.particles.is_empty() => {
                let (x, y) = self.escape.craft.screen_pos();
                self.finished = true;
                overlay::finish(Outcome::Settled { x, y }, window, cx);
                return false;
            }
            (false, _) => self.calm_since = None,
            _ => {}
        }
        cx.notify();
        true
    }

    /// Where the push comes out of the pet, and in which direction it blows.
    fn nozzle(&self) -> ((f32, f32), (f32, f32)) {
        let a = len(self.escape.thrust).max(1e-3);
        let exhaust = (-self.escape.thrust.0 / a, -self.escape.thrust.1 / a);
        let c = self.escape.craft.center();
        let (l, t, r, b) = self.escape.craft.body;
        // On the body's oval, a little inside its border.
        let at = (
            c.0 + exhaust.0 * (r - l) * 0.40,
            c.1 + exhaust.1 * (b - t) * 0.44,
        );
        (at, exhaust)
    }

    /// Spawns flame, bubbles or gas out of the nozzle, opposite to the thrust.
    fn emit(&mut self, effect: Thruster, now: Instant) {
        let intensity = self.escape.intensity;
        if intensity < 0.015 || now.duration_since(self.last_emit) < Duration::from_millis(10) {
            return;
        }
        self.last_emit = now;
        let sf = self.escape.craft.sf;
        let vel = self.escape.craft.vel;
        let (nozzle, exhaust) = self.nozzle();
        let i = intensity.sqrt();
        let (count, spread) = match effect {
            Thruster::Gas => (2 + (i * 3.0) as usize, 0.16),
            Thruster::Fire => (1 + (i * 3.0) as usize, 0.35),
            Thruster::Bubbles => (usize::from(fastrand::f32() < 0.35 + 0.6 * i), 0.35),
        };
        for _ in 0..count {
            let a = rand_range(-spread, spread);
            let dir = (
                exhaust.0 * a.cos() - exhaust.1 * a.sin(),
                exhaust.0 * a.sin() + exhaust.1 * a.cos(),
            );
            let (speed, size, life) = match effect {
                Thruster::Gas => (
                    rand_range(450., 1100.) * sf * (0.35 + 0.65 * i),
                    rand_range(5., 9.) * sf * (0.6 + 0.6 * i),
                    rand_range(0.22, 0.5),
                ),
                Thruster::Fire => (
                    rand_range(250., 650.) * sf * (0.4 + i),
                    rand_range(10., 18.) * sf * (0.5 + 1.4 * i),
                    rand_range(0.18, 0.38),
                ),
                Thruster::Bubbles => (
                    rand_range(80., 260.) * sf * (0.4 + i),
                    rand_range(6., 14.) * sf * (0.6 + 1.0 * i),
                    rand_range(0.7, 1.3),
                ),
            };
            self.particles.push(Particle {
                x: nozzle.0 + rand_range(-3., 3.) * sf,
                y: nozzle.1 + rand_range(-3., 3.) * sf,
                vx: dir.0 * speed + vel.0 * 0.25,
                vy: dir.1 * speed + vel.1 * 0.25,
                size,
                born: now,
                life,
                seed: fastrand::f32() * 10.,
            });
        }
        // Now and then, a tiny puff out of one side, as if trimming the turn.
        if effect == Thruster::Gas && fastrand::f32() < 0.10 {
            let side = if fastrand::bool() { 1. } else { -1. };
            let out = (-exhaust.1 * side, exhaust.0 * side);
            let (l, t, r, b) = self.escape.craft.body;
            let c = self.escape.craft.center();
            for _ in 0..4 {
                let speed = rand_range(120., 320.) * sf;
                self.particles.push(Particle {
                    x: c.0 + out.0 * (r - l) * 0.42,
                    y: c.1 + out.1 * (b - t) * 0.42,
                    vx: out.0 * speed + rand_range(-30., 30.) * sf + vel.0 * 0.25,
                    vy: out.1 * speed + rand_range(-30., 30.) * sf + vel.1 * 0.25,
                    size: rand_range(3., 5.) * sf,
                    born: now,
                    life: rand_range(0.15, 0.3),
                    seed: 0.,
                });
            }
        }
    }

    fn update_particles(&mut self, effect: Thruster, dt: f32, now: Instant) {
        let sf = self.escape.craft.sf;
        for p in &mut self.particles {
            match effect {
                Thruster::Gas => {
                    p.vx *= (1.0 - 5.0 * dt).max(0.);
                    p.vy *= (1.0 - 5.0 * dt).max(0.);
                }
                Thruster::Fire => {
                    p.vx *= (1.0 - 3.0 * dt).max(0.);
                    p.vy *= (1.0 - 3.0 * dt).max(0.);
                    p.vy -= 120. * sf * dt; // hot gas rises
                }
                Thruster::Bubbles => {
                    p.vx *= (1.0 - 2.2 * dt).max(0.);
                    p.vy *= (1.0 - 2.2 * dt).max(0.);
                    p.vy -= 90. * sf * dt; // buoyancy
                    let t = now.duration_since(p.born).as_secs_f32();
                    p.vx += (t * 9. + p.seed).sin() * 120. * sf * dt; // wobble
                }
            }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
        }
        self.particles
            .retain(|p| now.duration_since(p.born).as_secs_f32() < p.life);
    }

    fn face(&self, now: Instant) -> (usize, usize) {
        let recipes = &self.pet.recipes;
        if self.escape.propulsion == Thruster::Gas {
            let r = recipes.get(Action::StalkedThrusters);
            return (r.row, r.frame(now.duration_since(self.started), None).0);
        }
        if len(self.escape.craft.vel) < 250. * self.escape.craft.sf {
            // Escaping slowly (default: waving).
            let r = recipes.get(Action::StalkedAnnoyed);
            return (r.row, r.frame(now.duration_since(self.started), None).0);
        }
        // Escaping fast (default: the running rows), cycling with speed.
        let r = recipes.get(if self.facing_right {
            Action::StalkedEscapeRight
        } else {
            Action::StalkedEscapeLeft
        });
        (r.row, r.cycle(self.run_phase as usize))
    }
}

impl Render for StalkedView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let sf = window.scale_factor();
        let l = |v: f32| v / sf;
        let now = Instant::now();
        let effect = self.escape.propulsion;
        let mut root = div().size_full().relative();

        for p in &self.particles {
            let t = (now.duration_since(p.born).as_secs_f32() / p.life).clamp(0., 1.);
            match effect {
                Thruster::Gas => {
                    // Dense and bright at the nozzle, then wide and thin.
                    let size = p.size * (1.0 + 3.6 * t);
                    let alpha = 0.55 * (1.0 - t) * (1.0 - t);
                    let color = hsla(0.56, 0.35, 0.96, alpha);
                    let glow = hsla(0.56, 0.45, 0.88, alpha * 0.7);
                    root = root.child(smoke_puff(l(p.x), l(p.y), l(size), color, glow));
                }
                Thruster::Fire => {
                    // White-yellow core -> orange -> dark red, shrinking and fading.
                    let size = p.size * (1.0 - 0.55 * t);
                    let hue = 0.15 - 0.15 * t;
                    let light = 0.85 - 0.45 * t;
                    let alpha = (1.0 - t).powf(1.4);
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(l(p.x - size / 2.)))
                            .top(px(l(p.y - size / 2.)))
                            .size(px(l(size)))
                            .rounded_full()
                            .bg(hsla(hue, 1.0, light, alpha * 0.9))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(0.), hsla(0.07, 1.0, 0.55, alpha * 0.8))
                                    .blur_radius(px(l(size * 0.9)))
                                    .spread_radius(px(l(size * 0.1))),
                            ]),
                    );
                }
                Thruster::Bubbles => {
                    let size = p.size * (1.0 + 0.5 * t);
                    // Pop: fade out quickly at the very end.
                    let alpha = if t > 0.85 { (1.0 - t) / 0.15 } else { 1.0 };
                    root = root.child(
                        div()
                            .absolute()
                            .left(px(l(p.x - size / 2.)))
                            .top(px(l(p.y - size / 2.)))
                            .size(px(l(size)))
                            .rounded_full()
                            .border(px(1.5))
                            .border_color(hsla(0.55, 0.75, 0.82, 0.85 * alpha))
                            .bg(hsla(0.55, 0.7, 0.85, 0.12 * alpha))
                            .child(
                                // Little highlight.
                                div()
                                    .absolute()
                                    .left(px(l(size) * 0.2))
                                    .top(px(l(size) * 0.18))
                                    .size(px((l(size) * 0.22).max(2.)))
                                    .rounded_full()
                                    .bg(hsla(0., 0., 1., 0.8 * alpha)),
                            ),
                    );
                }
            }
        }

        // Rocket glow at the nozzle, sized by the thrust.
        let intensity = self.escape.intensity;
        if effect == Thruster::Fire && intensity > 0.02 {
            let (n, _) = self.nozzle();
            let size = l((14. + 30. * intensity.sqrt()) * sf);
            root = root.child(
                div()
                    .absolute()
                    .left(px(l(n.0) - size / 2.))
                    .top(px(l(n.1) - size / 2.))
                    .size(px(size))
                    .rounded_full()
                    .bg(hsla(0.13, 1.0, 0.8, 0.85))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), hsla(0.08, 1.0, 0.55, 0.9))
                            .blur_radius(px(size))
                            .spread_radius(px(size * 0.2)),
                    ]),
            );
        }

        let (r, c) = self.face(now);
        let craft = &self.escape.craft;
        let frame = self.pet.frame(r, c);
        root = root.child(
            img(frame.image.clone())
                .absolute()
                .left(px(l(craft.pos.0)))
                .top(px(l(craft.pos.1)))
                .w(px(l(craft.win.0)))
                .h(px(l(craft.win.1))),
        );
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FlightRange;
    use crate::monitors::tests::owner;

    const PET: PetShape = PetShape {
        body: (30, 25, 163, 202),
        size: 0.8,
    };
    const ALL: [Thruster; 3] = [Thruster::Gas, Thruster::Fire, Thruster::Bubbles];
    const DT: f32 = 0.004;

    /// The pet on the owner's monitors, its window corner at a screen position.
    fn escape(x: i32, y: i32, range: FlightRange, propulsion: Thruster) -> Escape {
        let rect = owner().pet_rect(&PET, [x, y]);
        let travel = owner().travel(range, PET.body_at(rect));
        Escape::new(Craft::new(travel, PET, rect, 1.0), propulsion)
    }

    /// Already past the take-off, at rest.
    fn floating(x: i32, y: i32, range: FlightRange, propulsion: Thruster) -> Escape {
        Escape {
            takeoff: 0.,
            ..escape(x, y, range, propulsion)
        }
    }

    fn center(e: &Escape) -> (f32, f32) {
        let c = e.craft.center();
        let o = e.craft.travel.overlay;
        (c.0 + o.x as f32, c.1 + o.y as f32)
    }

    /// Screen position to overlay px.
    fn rel(e: &Escape, (x, y): (f32, f32)) -> (f32, f32) {
        let o = e.craft.travel.overlay;
        (x - o.x as f32, y - o.y as f32)
    }

    #[test]
    fn it_starts_to_move_at_twice_the_old_distance() {
        for p in ALL {
            let moved = |dist: f32| {
                let mut e = floating(900, 400, FlightRange::All, p);
                let c = e.craft.center();
                let cursor = (c.0 - dist, c.1);
                for _ in 0..100 {
                    e.step(DT, cursor, 1.0);
                }
                e.craft.center().0 - c.0
            };
            // 20% of 1920 is 384; before it was 192.
            assert!(moved(380.) > 5., "{p:?}");
            assert_eq!(moved(390.), 0., "{p:?}");
            // Closer, faster.
            assert!(moved(100.) > 2. * moved(300.), "{p:?}");
        }
        // The portrait monitor is 1080 px wide: 216.
        let mut e = floating(2400, 400, FlightRange::All, Thruster::Gas);
        let c = e.craft.center();
        e.step(DT, (c.0 - 220., c.1), 1.0);
        assert!(e.safe);
        e.step(DT, (c.0 - 210., c.1), 1.0);
        assert!(!e.safe);
    }

    #[test]
    fn it_takes_off_upwards_with_every_propulsion() {
        for p in ALL {
            // On the primary's floor, pressed at its centre.
            let mut e = escape(900, 870, FlightRange::All, p);
            let start = center(&e);
            let cursor = rel(&e, start);
            e.step(DT, cursor, 1.0);
            assert_eq!(e.craft.vel, (0., -TAKEOFF_SPEED), "{p:?}: at once");
            // Pushed up: the jet comes out downwards.
            assert!(e.thrust.1 < 0. && e.thrust.0 == 0., "{p:?}");
            while e.takeoff > 0. {
                e.step(DT, cursor, 1.0);
            }
            let c = center(&e);
            assert!((start.1 - c.1 - 260.).abs() < 10., "{p:?}: {c:?}");
            assert_eq!(c.0, start.0, "{p:?}");
        }
    }

    #[test]
    fn without_room_above_it_bounces_like_a_throw() {
        for p in ALL {
            // Against the top of the portrait monitor.
            let mut e = escape(2400, -615 - 20, FlightRange::All, p);
            let cursor = e.craft.center();
            e.step(DT, cursor, 1.0);
            assert_eq!(e.takeoff, 0., "{p:?}");
            assert_eq!(e.craft.vel.1, TAKEOFF_SPEED * 0.6, "{p:?}");
            for _ in 0..1000 {
                e.step(DT, cursor, 1.0);
                assert!(e.craft.travel.area.contains(e.craft.body_at(e.craft.pos)));
            }
            assert!(e.safe, "{p:?}");
        }
    }

    /// Chases the pet with a mouse that moves at `speed` px/s towards it and
    /// stops `stop` px away.
    fn chase(e: &mut Escape, from: (f32, f32), speed: f32, stop: f32, secs: f32) -> (f32, f32) {
        let mut mouse = rel(e, from);
        for _ in 0..(secs / DT) as usize {
            let c = e.craft.center();
            let d = (c.0 - mouse.0, c.1 - mouse.1);
            let far = len(d);
            if far > stop {
                let k = (speed * DT).min(far - stop) / far;
                mouse = (mouse.0 + d.0 * k, mouse.1 + d.1 * k);
            }
            e.step(DT, mouse, 1.0);
            assert!(
                e.craft.travel.area.contains(e.craft.body_at(e.craft.pos)),
                "{:?}",
                e.craft.pos
            );
        }
        mouse
    }

    #[test]
    fn it_crosses_to_the_other_monitor_only_when_allowed() {
        for p in ALL {
            let mut right = [0f32; 2];
            for (i, range) in [FlightRange::All, FlightRange::Monitor].iter().enumerate() {
                let mut e = floating(1500, 450, *range, p);
                let mut mouse = (1300., 530.);
                for _ in 0..500 {
                    mouse.0 += 1200. * DT;
                    let at = rel(&e, mouse);
                    e.step(DT, at, 1.0);
                    right[i] = right[i].max(center(&e).0);
                }
            }
            assert!(right[0] > 1980., "{p:?}: {right:?}");
            assert!(right[1] < 1920., "{p:?}: {right:?}");
        }
    }

    #[test]
    fn jets_push_away_from_the_mouse_with_drifting_in_between() {
        let mut e = floating(900, 400, FlightRange::All, Thruster::Gas);
        let (mut bursts, mut drifting, mut was) = (0, 0, false);
        for _ in 0..250 {
            // The mouse stays 200 px to the left.
            let c = e.craft.center();
            let before = e.craft.vel;
            e.step(DT, (c.0 - 200., c.1), 1.0);
            let on = e.intensity > 0.;
            if on && !was {
                bursts += 1;
                if bursts == 1 {
                    assert!(e.thrust.0 > 0. && e.thrust.1.abs() < 1., "{:?}", e.thrust);
                }
            }
            if !on {
                drifting += 1;
                assert_eq!(e.craft.vel, before, "no push, no drag");
            }
            was = on;
        }
        assert!(bursts >= 3, "{bursts}");
        assert!(drifting > 80, "{drifting}");
        assert!(e.craft.vel.0 > 200., "{:?}", e.craft.vel);
    }

    /// Steps with a still mouse until the mode would end.
    fn until_calm(e: &mut Escape, mouse: (f32, f32), secs: f32) -> bool {
        let mut calm = 0.;
        for _ in 0..(secs / DT) as usize {
            e.step(DT, mouse, 1.0);
            calm = if e.calm() { calm + DT } else { 0. };
            if calm > CALM_FOR.as_secs_f32() {
                return true;
            }
        }
        false
    }

    #[test]
    fn it_never_stays_stuck_in_a_corner() {
        fastrand::seed(3);
        let far = 5000;
        for p in ALL {
            for range in [FlightRange::All, FlightRange::Monitor] {
                // Every corner of both monitors, the inner ones included.
                for (x, y) in [
                    (0, 0),
                    (0, far),
                    (1760, 0),
                    (1760, far),
                    (1925, -far),
                    (1925, far),
                    (far, -far),
                    (far, far),
                ] {
                    // A mouse that is simply there...
                    for (dx, dy) in [
                        (0., 0.),
                        (60., 60.),
                        (-150., 90.),
                        (170., -20.),
                        (-5., 150.),
                    ] {
                        let mut e = cornered(x, y, range, p);
                        let c = e.craft.center();
                        let ok = until_calm(&mut e, (c.0 + dx, c.1 + dy), 20.);
                        assert!(
                            ok,
                            "{p:?} {range:?} {x},{y} mouse {dx},{dy}: {:?}",
                            e.craft.pos
                        );
                    }
                    // ...and one that comes at it and stops.
                    for speed in [150., 600., 2500.] {
                        let mut e = cornered(x, y, range, p);
                        let c = center(&e);
                        let from = (c.0 + 300., c.1 - 250.);
                        let mouse = chase(&mut e, from, speed, 120., 3.);
                        let ok = until_calm(&mut e, mouse, 20.);
                        assert!(ok, "{p:?} {range:?} {x},{y} at {speed}: {:?}", e.craft.pos);
                    }
                }
            }
        }
    }

    /// Past the take-off, pushed into the corner nearest to a screen point.
    fn cornered(x: i32, y: i32, range: FlightRange, p: Thruster) -> Escape {
        let rect = owner().pet_rect(&PET, [x, y]);
        let r = owner().nearest_inside(rect, &PET).unwrap();
        floating(r.x, r.y, range, p)
    }
}
