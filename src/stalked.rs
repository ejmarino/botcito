//! Stalked mode: click the pet too many times in a row and it gets annoyed and
//! runs away from the mouse.
//!
//! The pet floats with inertia and no gravity. Inside its "safe radius" (10% of
//! the screen width) it thrusts away from the cursor, harder the closer the
//! cursor gets (exponentially), and screen edges push it back so it curves
//! along them instead of getting stuck. Outside the radius it brakes gently.
//! Thrust is drawn as a rocket flame or a stream of bubbles. The mode ends when
//! the pet has calmly come to a stop, or when the user manages to grab it.
//!
//! Like the slingshot, everything is drawn in a full-screen overlay
//! (see `overlay.rs`); physics run in physical pixels relative to it.

use crate::app::AppState;
use crate::config::Thruster;
use crate::overlay::{self, Catcher, Outcome};
use crate::pet::{CELL_H, CELL_W, Pet};
use crate::platform::{self, Rect};
use crate::recipes::Action;
use gpui::{
    App, BoxShadow, Context, IntoElement, ParentElement, Render, Styled, Task, Window, div, hsla,
    img, px,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Safe distance from the cursor, as a fraction of the work-area width.
const SAFE_FRACTION: f32 = 0.10;
/// Top escape speed at 100% (logical px/s), reached with the cursor on the pet.
const MAX_SPEED: f32 = 3200.0;
/// Acceleration available to escape (logical px/s² at 100%).
const ESCAPE_ACCEL: f32 = 26000.0;
/// Gentle braking once safe (logical px/s²).
const BRAKE_ACCEL: f32 = 350.0;
/// Steepness of the exponential speed-vs-distance curve.
const EXP_STEEPNESS: f32 = 3.0;
/// How long the pet glares before running.
const ANNOYED_FOR: Duration = Duration::from_millis(700);
/// Clicks right after activation are ignored for this long, so an extra click
/// in the burst that annoyed the pet does not grab it straight away.
const GRAB_GRACE: Duration = Duration::from_secs(1);
/// Stopped for this long (and safe) = mode over.
const CALM_FOR: Duration = Duration::from_millis(800);

pub struct Start {
    pub pet: Rc<Pet>,
    pub pet_handle: platform::Handle,
    /// Pet window rectangle (screen, physical px).
    pub pet_rect: Rect,
}

pub fn start(start: Start, cx: &mut App) {
    let r = start.pet_rect;
    let state = cx.global::<AppState>();
    let area = state
        .layout
        .monitor_at(state.pet_shape().body_at(r).center())
        .map_or(r, |m| m.work);
    overlay::open(area, cx, move |window, cx| {
        StalkedView::new(start, area, window, cx)
    });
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
    area: Rect,
    /// Monitor change the overlay was opened after.
    layout_gen: u64,
    sf: f32,
    win: (f32, f32),
    body: (f32, f32, f32, f32),
    pos: (f32, f32),
    vel: (f32, f32),
    /// Current thrust (physical px/s²) and its strength 0..1, for the effects.
    thrust: (f32, f32),
    intensity: f32,
    started: Instant,
    calm_since: Option<Instant>,
    facing_right: bool,
    run_phase: f32,
    last_tick: Instant,
    last_emit: Instant,
    particles: Vec<Particle>,
    catcher: Catcher,
    finished: bool,
    _ticker: Task<()>,
}

fn rand_range(lo: f32, hi: f32) -> f32 {
    lo + fastrand::f32() * (hi - lo)
}

fn len(v: (f32, f32)) -> f32 {
    (v.0 * v.0 + v.1 * v.1).sqrt()
}

impl StalkedView {
    fn new(start: Start, area: Rect, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
        let r = start.pet_rect;
        let sx = r.w as f32 / CELL_W as f32;
        let sy = r.h as f32 / CELL_H as f32;
        let (bx0, by0, bx1, by1) = start.pet.body;
        let now = Instant::now();
        Self {
            pet_handle: start.pet_handle,
            pet: start.pet,
            pet_hidden: false,
            area,
            layout_gen: cx.global::<AppState>().layout_gen,
            sf: window.scale_factor(),
            win: (r.w as f32, r.h as f32),
            body: (
                bx0 as f32 * sx,
                by0 as f32 * sy,
                bx1 as f32 * sx,
                by1 as f32 * sy,
            ),
            pos: ((r.x - area.x) as f32, (r.y - area.y) as f32),
            vel: (0., 0.),
            thrust: (0., 0.),
            intensity: 0.,
            started: now,
            calm_since: None,
            facing_right: true,
            run_phase: 0.,
            last_tick: now,
            last_emit: now,
            particles: Vec::new(),
            catcher: Catcher::new(window),
            finished: false,
            _ticker: ticker,
        }
    }

    fn center(&self) -> (f32, f32) {
        (
            self.pos.0 + (self.body.0 + self.body.2) / 2.,
            self.pos.1 + (self.body.1 + self.body.3) / 2.,
        )
    }

    fn annoyed(&self, now: Instant) -> bool {
        now.duration_since(self.started) < ANNOYED_FOR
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
        self.sf = window.scale_factor();
        if !self.pet_hidden {
            platform::set_visible(self.pet_handle, false);
            self.pet_hidden = true;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.05);
        self.last_tick = now;

        // Grabbed?
        let (bx0, by0, bx1, by1) = self.body;
        let body = (
            self.pos.0 + bx0,
            self.pos.1 + by0,
            self.pos.0 + bx1,
            self.pos.1 + by1,
        );
        let can_grab = now.duration_since(self.started) >= GRAB_GRACE;
        if let Some(cursor) = self
            .catcher
            .check_if(can_grab, self.area, body, 4. * self.sf)
        {
            let (x, y) = self.screen_pos();
            self.finished = true;
            overlay::finish(Outcome::Caught { x, y, cursor }, window, cx);
            return false;
        }

        let cfg = &cx.global::<AppState>().config;
        let speed_mult = cfg.stalked_speed as f32 / 100.;
        let fps_limit = cfg.drag_max_fps;
        let effect = cfg.stalked_effect;

        if !self.annoyed(now) {
            let steps = (dt / 0.004).ceil().max(1.0) as usize;
            for _ in 0..steps {
                self.step(dt / steps as f32, speed_mult);
            }
        }

        // Pose: run cycle facing the direction of travel when moving fast.
        let speed = len(self.vel);
        if self.vel.0 > 60. * self.sf {
            self.facing_right = true;
        } else if self.vel.0 < -60. * self.sf {
            self.facing_right = false;
        }
        let mut fps = (speed / (110. * self.sf)).clamp(4., 22.);
        if fps_limit > 0 {
            fps = fps.min(fps_limit as f32);
        }
        self.run_phase += fps * dt;

        self.emit(effect, now);
        self.update_particles(effect, dt, now);

        // Over when it has calmly stopped away from the cursor.
        let calm = !self.annoyed(now) && speed < 12. * self.sf && self.intensity < 0.02;
        match (calm, self.calm_since) {
            (true, None) => self.calm_since = Some(now),
            (true, Some(t)) if now.duration_since(t) > CALM_FOR && self.particles.is_empty() => {
                let (x, y) = self.screen_pos();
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

    fn screen_pos(&self) -> (i32, i32) {
        (
            self.area.x + self.pos.0.round() as i32,
            self.area.y + self.pos.1.round() as i32,
        )
    }

    fn step(&mut self, dt: f32, speed_mult: f32) {
        let sf = self.sf;
        let (w, h) = (self.area.w as f32, self.area.h as f32);
        let safe = SAFE_FRACTION * w;
        let (cx_, cy_) = platform::cursor_pos();
        let cursor = ((cx_ - self.area.x) as f32, (cy_ - self.area.y) as f32);
        let c = self.center();
        let d = (c.0 - cursor.0, c.1 - cursor.1);
        let dist = len(d);

        let max_accel = ESCAPE_ACCEL * sf * speed_mult;
        let mut accel = (0., 0.);
        if dist < safe {
            // Away from the cursor...
            let away = if dist > 0.5 {
                (d.0 / dist, d.1 / dist)
            } else {
                let a = fastrand::f32() * std::f32::consts::TAU;
                (a.cos(), a.sin())
            };
            // ...bent by the screen edges, which repel it the closer it gets.
            let margin = safe * 0.9;
            let (bx0, by0, bx1, by1) = self.body;
            let gaps = [
                (self.pos.0 + bx0, (1., 0.)),        // left edge pushes right
                (w - (self.pos.0 + bx1), (-1., 0.)), // right edge pushes left
                (self.pos.1 + by0, (0., 1.)),        // top edge pushes down
                (h - (self.pos.1 + by1), (0., -1.)), // bottom edge pushes up
            ];
            let mut dir = away;
            for (gap, n) in gaps {
                if gap < margin {
                    let k = (1.0 - gap.max(0.) / margin).powi(2) * 2.2;
                    dir.0 += n.0 * k;
                    dir.1 += n.1 * k;
                }
            }
            let dl = len(dir);
            let dir = if dl > 0.01 {
                (dir.0 / dl, dir.1 / dl)
            } else {
                // Cornered head-on: slip sideways.
                (-away.1, away.0)
            };
            // Exponential urgency: ~0 at the edge of the safe radius, max at the centre.
            let closeness = 1.0 - dist / safe;
            let urgency = ((EXP_STEEPNESS * closeness).exp() - 1.0) / (EXP_STEEPNESS.exp() - 1.0);
            let target = MAX_SPEED * sf * speed_mult * urgency.max(0.08);
            let want = (dir.0 * target, dir.1 * target);
            accel = ((want.0 - self.vel.0) * 14., (want.1 - self.vel.1) * 14.);
            let a = len(accel);
            if a > max_accel {
                accel = (accel.0 * max_accel / a, accel.1 * max_accel / a);
            }
        } else {
            // Safe: brake slowly and calmly.
            let v = len(self.vel);
            if v > 0.0 {
                let a = (BRAKE_ACCEL * sf).min(v / dt);
                accel = (-self.vel.0 / v * a, -self.vel.1 / v * a);
            }
        }
        self.thrust = accel;
        self.intensity = (len(accel) / max_accel).clamp(0., 1.);
        self.vel.0 += accel.0 * dt;
        self.vel.1 += accel.1 * dt;
        self.pos.0 += self.vel.0 * dt;
        self.pos.1 += self.vel.1 * dt;

        // Hard limits: stay on screen, losing the speed that pushes outwards.
        let (bx0, by0, bx1, by1) = self.body;
        if self.pos.0 + bx0 < 0. {
            self.pos.0 = -bx0;
            self.vel.0 = self.vel.0.max(0.);
        }
        if self.pos.0 + bx1 > w {
            self.pos.0 = w - bx1;
            self.vel.0 = self.vel.0.min(0.);
        }
        if self.pos.1 + by0 < 0. {
            self.pos.1 = -by0;
            self.vel.1 = self.vel.1.max(0.);
        }
        if self.pos.1 + by1 > h {
            self.pos.1 = h - by1;
            self.vel.1 = self.vel.1.min(0.);
        }
    }

    /// Spawns flame or bubble particles out of the "nozzle", opposite to the thrust.
    fn emit(&mut self, effect: Thruster, now: Instant) {
        if self.intensity < 0.015 || now.duration_since(self.last_emit) < Duration::from_millis(10)
        {
            return;
        }
        self.last_emit = now;
        let sf = self.sf;
        let a = len(self.thrust).max(1e-3);
        let exhaust = (-self.thrust.0 / a, -self.thrust.1 / a);
        let c = self.center();
        let radius = (self.body.2 - self.body.0).min(self.body.3 - self.body.1) * 0.42;
        let nozzle = (c.0 + exhaust.0 * radius, c.1 + exhaust.1 * radius);
        let i = self.intensity.sqrt();
        let count = match effect {
            Thruster::Fire => 1 + (i * 3.0) as usize,
            Thruster::Bubbles => usize::from(fastrand::f32() < 0.35 + 0.6 * i),
        };
        for _ in 0..count {
            let spread = rand_range(-0.35, 0.35);
            let dir = (
                exhaust.0 * spread.cos() - exhaust.1 * spread.sin(),
                exhaust.0 * spread.sin() + exhaust.1 * spread.cos(),
            );
            let (speed, size, life) = match effect {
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
                vx: dir.0 * speed + self.vel.0 * 0.25,
                vy: dir.1 * speed + self.vel.1 * 0.25,
                size,
                born: now,
                life,
                seed: fastrand::f32() * 10.,
            });
        }
    }

    fn update_particles(&mut self, effect: Thruster, dt: f32, now: Instant) {
        let sf = self.sf;
        for p in &mut self.particles {
            match effect {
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
        if self.annoyed(now) || len(self.vel) < 250. * self.sf {
            // Annoyed or escaping slowly (default: waving).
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sf = window.scale_factor();
        let l = |v: f32| v / sf;
        let now = Instant::now();
        let effect = cx.global::<AppState>().config.stalked_effect;
        let mut root = div().size_full().relative();

        for p in &self.particles {
            let t = (now.duration_since(p.born).as_secs_f32() / p.life).clamp(0., 1.);
            match effect {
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
        if effect == Thruster::Fire && self.intensity > 0.02 {
            let a = len(self.thrust).max(1e-3);
            let exhaust = (-self.thrust.0 / a, -self.thrust.1 / a);
            let c = self.center();
            let radius = (self.body.2 - self.body.0).min(self.body.3 - self.body.1) * 0.42;
            let n = (c.0 + exhaust.0 * radius, c.1 + exhaust.1 * radius);
            let size = l((14. + 30. * self.intensity.sqrt()) * sf);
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
        let frame = self.pet.frame(r, c);
        root = root.child(
            img(frame.image.clone())
                .absolute()
                .left(px(l(self.pos.0)))
                .top(px(l(self.pos.1)))
                .w(px(l(self.win.0)))
                .h(px(l(self.win.1))),
        );

        // Anger mark while glaring.
        if self.annoyed(now) {
            let t = now.duration_since(self.started).as_secs_f32();
            let pop = (t * 8.).min(1.0);
            root = root.child(
                div()
                    .absolute()
                    .left(px(l(self.pos.0 + self.body.2) - 6.))
                    .top(px(l(self.pos.1 + self.body.1) - 18.))
                    .text_size(px(26. * pop))
                    .font_weight(gpui::FontWeight::BLACK)
                    .text_color(hsla(0.0, 0.85, 0.5, 1.0))
                    .child("!"),
            );
        }
        root
    }
}
