//! The slingshot: press the assistant, pull back and let go.
//!
//! A fork and a rubber band hold it while it is pulled, with a dotted preview of
//! the flight. Then it flies with gravity, leaves a smoke trail, and throws sparks
//! and shock rings when it slams into the edges. When it comes to rest it gets up
//! and walks back, or stays there.
//!
//! All physics run in pixels of the screen; tunables are in logical pixels, to be
//! multiplied by the scale factor.

use action_plugin::pet_space::flight::{Craft, Flyer, Hit};
use action_plugin::pet_space::monitors::{Area, Axis};
use action_plugin::{Circle, Drawing, End, Input, Interaction, Rng, Start, Step, hsla, math};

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
/// Safety net: the flight never takes longer than this, in seconds.
const MAX_FLIGHT: f64 = 15.0;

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
    /// Since when.
    Landed(f64),
}

struct Smoke {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    born: f64,
    life: f32,
}

struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    born: f64,
    life: f32,
}

struct Ring {
    x: f32,
    y: f32,
    strength: f32,
    born: f64,
}

action_plugin::plugin!(Slingshot);

pub struct Slingshot {
    /// The pet: where it is, its size and speed, and where it may fly.
    craft: Craft,
    start: (f32, f32),
    anchor: (f32, f32),
    mass: f32,
    /// Walk back to the launch point after landing.
    return_home: bool,
    /// Show the dotted preview while aiming.
    trajectory: bool,
    max_fps: u32,
    rng: Rng,
    /// Every time here is in seconds since the press.
    phase: Phase,
    launched_at: f64,
    /// Window top-left (overlay px) at the moment of release.
    release_pos: (f32, f32),
    /// When the keys were let go while aiming.
    keys_released_at: Option<f64>,
    /// Flight pose: facing direction and running-cycle position (in frames).
    facing_right: bool,
    flail_phase: f32,
    settling_since: Option<f64>,
    last_smoke: f64,
    smoke: Vec<Smoke>,
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    /// It slammed into something in this flight, hard enough for sparks.
    hit_hard: bool,
}

fn rand_range(rng: &mut Rng, lo: f32, hi: f32) -> f32 {
    lo + rng.f32() * (hi - lo)
}

impl Slingshot {
    /// The pet about to fly from where it was pulled to.
    fn launched(&self) -> Flyer {
        Flyer {
            vel: self.launch_velocity(),
            ..self.craft.free_flyer()
        }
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

    fn step(&mut self, dt: f32, now: f64) {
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
                (true, Some(t)) if now - t > 0.25 => {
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
    fn impact(&mut self, speed: f32, at: (f32, f32), n: (f32, f32), now: f64) {
        let sf = self.craft.sf;
        let threshold = SPARK_SPEED * sf;
        if speed > threshold {
            self.hit_hard = true;
            let power = speed / threshold;
            let count = (8.0 + (power - 1.0) * 18.0).min(42.0) as usize;
            for _ in 0..count {
                let along = rand_range(&mut self.rng, -1.0, 1.0) * 650. * sf * power.min(2.5);
                let out = rand_range(&mut self.rng, 150., 750.) * sf * power.min(2.5);
                self.sparks.push(Spark {
                    x: at.0,
                    y: at.1,
                    vx: n.0 * out + n.1.abs() * along,
                    vy: n.1 * out + n.0.abs() * along,
                    born: now,
                    life: rand_range(&mut self.rng, 0.25, 0.6),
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
                    x: at.0 + rand_range(&mut self.rng, -20., 20.) * sf,
                    y: at.1 - 4. * sf,
                    vx: n.0 * rand_range(&mut self.rng, 40., 120.) * sf
                        + n.1.abs() * rand_range(&mut self.rng, -120., 120.) * sf,
                    vy: n.1 * rand_range(&mut self.rng, 40., 120.) * sf,
                    size: rand_range(&mut self.rng, 8., 14.) * sf,
                    born: now,
                    life: rand_range(&mut self.rng, 0.4, 0.7),
                });
            }
        }
    }

    /// Turns towards the horizontal direction of travel and advances the
    /// arm/leg cycle in proportion to the speed (capped by the drag fps limit).
    fn update_flail(&mut self, dt: f32) {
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
        if self.max_fps > 0 {
            fps = fps.min(self.max_fps as f32);
        }
        self.flail_phase += fps * dt;
    }

    fn emit_smoke(&mut self, now: f64) {
        let speed =
            (self.craft.vel.0 * self.craft.vel.0 + self.craft.vel.1 * self.craft.vel.1).sqrt();
        if speed < SMOKE_SPEED * self.craft.sf || now - self.last_smoke < 0.014 {
            return;
        }
        self.last_smoke = now;
        let (cx_, cy_) = self.craft.center();
        let sf = self.craft.sf;
        // Emit a bit behind the pet, against the direction of travel.
        let back = (-self.craft.vel.0 / speed, -self.craft.vel.1 / speed);
        let behind = (self.craft.body.2 - self.craft.body.0) * 0.3;
        self.smoke.push(Smoke {
            x: cx_ + back.0 * behind + rand_range(&mut self.rng, -6., 6.) * sf,
            y: cy_ + back.1 * behind + rand_range(&mut self.rng, -6., 6.) * sf,
            vx: back.0 * 60. * sf + rand_range(&mut self.rng, -25., 25.) * sf,
            vy: back.1 * 60. * sf + rand_range(&mut self.rng, -25., 25.) * sf,
            size: rand_range(&mut self.rng, 10., 16.) * sf * (speed / (1500. * sf)).clamp(0.6, 1.6),
            born: now,
            life: rand_range(&mut self.rng, 0.6, 1.0),
        });
    }

    fn update_particles(&mut self, dt: f32, now: f64) {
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
        self.smoke.retain(|s| age(now, s.born) < s.life);
        self.sparks.retain(|s| age(now, s.born) < s.life);
        self.rings.retain(|r| age(now, r.born) < 0.45);
    }

    /// What it plays: the action, and how far it is.
    fn pose(&self, now: f64) -> (&'static str, f64) {
        match self.phase {
            // Being pulled back (default: waving, eyes open).
            Phase::Aim => ("slingshot_aim", now),
            // Flying: face the direction of travel, flailing arms and legs
            // (default: the running rows), faster the faster it goes.
            Phase::Flight if self.settling_since.is_none() => {
                let action = if self.facing_right {
                    "slingshot_flight_right"
                } else {
                    "slingshot_flight_left"
                };
                (action, self.flail_phase.into())
            }
            // Knocked out on the floor if it slammed into something (default:
            // failed col 5, held); otherwise just resting (idle).
            Phase::Landed(since) => (self.landed(), now - since),
            _ => (self.landed(), 0.),
        }
    }

    fn landed(&self) -> &'static str {
        if self.hit_hard {
            "slingshot_landed"
        } else {
            "slingshot_landed_soft"
        }
    }

    fn step_at(&self, now: f64, end: Option<End>) -> Step {
        let (action, progress) = self.pose(now);
        Step {
            in_hand: matches!(self.phase, Phase::Aim),
            end,
            ..Step::at(&self.craft, action, progress)
        }
    }
}

/// Seconds from `born` to `now`.
fn age(now: f64, born: f64) -> f32 {
    (now - born) as f32
}

impl Interaction for Slingshot {
    fn start(start: Start) -> Self {
        let craft = start.craft();
        let size = start.assistant.size;
        let mass = (start.assistant.area as f32 * size * size / REFERENCE_AREA).clamp(0.15, 6.0);
        let pos = craft.pos;
        Self {
            craft,
            start: pos,
            anchor: start.cursor,
            mass,
            return_home: start.settings.toggle("return_home"),
            trajectory: start.settings.toggle("trajectory"),
            max_fps: start.max_fps,
            rng: start.rng(),
            phase: Phase::Aim,
            launched_at: 0.,
            release_pos: pos,
            keys_released_at: None,
            facing_right: true,
            flail_phase: 0.0,
            settling_since: None,
            last_smoke: 0.,
            smoke: Vec::new(),
            sparks: Vec::new(),
            rings: Vec::new(),
            hit_hard: false,
        }
    }

    fn tick(&mut self, input: &Input) -> Step {
        let (now, dt) = (input.time, input.dt);
        match self.phase {
            Phase::Aim => {
                let mut dx = input.cursor.0 - self.anchor.0;
                let mut dy = input.cursor.1 - self.anchor.1;
                let len = (dx * dx + dy * dy).sqrt();
                let max = MAX_PULL * self.craft.sf;
                if len > max {
                    dx *= max / len;
                    dy *= max / len;
                }
                self.craft.pos = (self.start.0 + dx, self.start.1 + dy);
                if !input.button {
                    // Released the mouse: launch (checked before the keys, since people
                    // often let go of both at almost the same time).
                    if math::hypot(dx, dy) < MIN_PULL * self.craft.sf {
                        return self.step_at(now, Some(End::Cancelled));
                    }
                    self.craft.follow(self.launched());
                    self.release_pos = self.craft.pos;
                    self.phase = Phase::Flight;
                    self.facing_right = self.craft.vel.0 >= 0.;
                    self.launched_at = now;
                } else if input.keys {
                    self.keys_released_at = None;
                } else {
                    // Letting go of the keys while still holding the mouse
                    // cancels the shot. A short grace period avoids cancelling when the
                    // keys are released a hair before the mouse button.
                    let since = *self.keys_released_at.get_or_insert(now);
                    if now - since > 0.06 {
                        return self.step_at(now, Some(End::Cancelled));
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
                self.update_flail(dt);
                if now - self.launched_at > MAX_FLIGHT {
                    self.phase = Phase::Landed(now);
                }
            }
            Phase::Landed(since) => {
                if now - since > 0.7 {
                    let end = if self.return_home {
                        End::WalkTo(self.release_pos.0, self.release_pos.1)
                    } else {
                        End::GetUp
                    };
                    return self.step_at(now, Some(end));
                }
            }
        }
        self.update_particles(dt, now);
        self.step_at(now, None)
    }

    fn draw(&self, now: f64, scale: f32, out: &mut Drawing) {
        // Sizes here are in logical pixels of the overlay.
        let l = |v: f32| v * scale;

        // Smoke goes behind everything.
        for s in &self.smoke {
            let t = (age(now, s.born) / s.life).clamp(0., 1.);
            let size = s.size * (1.0 + 2.4 * t);
            let alpha = 0.30 * (1.0 - t) * (1.0 - t);
            let color = hsla(0.08, 0.08, 0.86 - 0.12 * t, alpha);
            let glow = hsla(0.08, 0.08, 0.9, alpha * 0.7);
            out.circle(Circle::puff(s.x, s.y, size, color, glow));
        }

        if let Phase::Aim = self.phase {
            let (ax, ay) = self.anchor;
            let at = |x: f32, y: f32| (ax + l(x), ay + l(y));
            let held = self.craft.center();
            let (pull_x, pull_y) = self.pull();
            let tension =
                ((pull_x * pull_x + pull_y * pull_y).sqrt() / (MAX_PULL * self.craft.sf)).min(1.0);
            let wood = hsla(0.07, 0.55, 0.30, 0.95);
            // Fork: handle and two arms.
            out.line(at(0., 8.), at(0., 60.), l(7.), wood);
            out.line(at(0., 10.), at(-20., -14.), l(6.), wood);
            out.line(at(0., 10.), at(20., -14.), l(6.), wood);
            // Rubber bands, thinner and redder as they stretch.
            let band = hsla(0.02 - 0.02 * tension, 0.65 + 0.3 * tension, 0.45, 0.95);
            let width = l(5.0 - 2.5 * tension);
            out.line(at(-20., -14.), held, width, band);
            out.line(at(20., -14.), held, width, band);
            if self.trajectory {
                self.draw_trajectory(scale, out);
            }
        }

        out.assistant();

        // Spark streaks, and then their glowing heads.
        for s in &self.sparks {
            let t = (age(now, s.born) / s.life).clamp(0., 1.);
            out.line(
                (s.x, s.y),
                (s.x - s.vx * 0.022, s.y - s.vy * 0.022),
                l(2.2 * (1.0 - t) + 0.6),
                hsla(0.10 + 0.04 * t, 1.0, 0.62 - 0.2 * t, 1.0 - t),
            );
        }
        for s in &self.sparks {
            let t = (age(now, s.born) / s.life).clamp(0., 1.);
            out.circle(Circle {
                x: s.x,
                y: s.y,
                size: l(5.0 * (1.0 - t) + 2.0),
                fill: hsla(0.14, 1.0, 0.85, 1.0 - t),
                glow: hsla(0.09, 1.0, 0.55, 0.9 * (1.0 - t)),
                blur: l(8.),
                spread: l(1.),
                ..Circle::default()
            });
        }

        // Shock rings at hard impacts.
        for ring in &self.rings {
            let t = (age(now, ring.born) / 0.45).clamp(0., 1.);
            out.circle(Circle {
                x: ring.x,
                y: ring.y,
                size: l(12. + 90. * ring.strength * t),
                border: l(3.0 * (1.0 - t) + 0.5),
                border_color: hsla(0.11, 1.0, 0.7, 0.9 * (1.0 - t)),
                glow: hsla(0.09, 1.0, 0.6, 0.6 * (1.0 - t)),
                blur: l(12.),
                ..Circle::default()
            });
        }
    }
}

impl Slingshot {
    /// The real flight up to the first hit: one dot every `DOT_SPACING` logical
    /// px along the path, fading out.
    fn draw_trajectory(&self, scale: f32, out: &mut Drawing) {
        const DOT_SPACING: f32 = 26.0;
        const DOTS: usize = 40;
        let mut dots = 0;
        let mut flyer = self.launched();
        let mut travelled = 0.0;
        for _ in 0..1000 {
            let from = flyer.body.center();
            let (hits, _) = fly(&mut flyer, &self.craft.travel.area, self.craft.sf, 0.004);
            let (x, y) = flyer.body.center();
            travelled += math::hypot(x - from.0, y - from.1);
            if hits.iter().any(Option::is_some) {
                break;
            }
            if travelled >= DOT_SPACING * scale {
                travelled = 0.0;
                let fade = 1.0 - dots as f32 / DOTS as f32;
                out.circle(Circle {
                    x,
                    y,
                    size: 6. * scale,
                    fill: hsla(0.0, 0.0, 1.0, 0.75 * fade),
                    glow: hsla(0.0, 0.0, 0.0, 0.35 * fade),
                    blur: 3. * scale,
                    ..Circle::default()
                });
                dots += 1;
                if dots == DOTS {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pet_space::FlightRange;
    use pet_space::monitors::Extent;
    use pet_space::monitors::testing::owner;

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
