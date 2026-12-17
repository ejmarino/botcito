//! "Catch me if you can": press the assistant and it runs away from the mouse.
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
//! The rules are in [`Escape`]; [`CatchMe`] adds the particles and the poses.

use action_plugin::pet_space::flight::Craft;
use action_plugin::pet_space::monitors::Axis;
use action_plugin::{Circle, Drawing, End, Input, Interaction, Rng, Start, Step, hsla, math};

/// What pushes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Thruster {
    /// Short jets like a satellite's, drifting in between.
    Gas,
    /// A continuous push, drawn as a flame...
    Fire,
    /// ...or as bubbles.
    Bubbles,
}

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
/// Stopped for this long (and safe) = mode over.
const CALM_FOR: f64 = 0.8;

fn len(v: (f32, f32)) -> f32 {
    math::hypot(v.0, v.1)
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
    rng: Rng,
}

impl Escape {
    fn new(mut craft: Craft, propulsion: Thruster, rng: Rng) -> Self {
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
            rng,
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
            let a = self.rng.f32() * std::f32::consts::TAU;
            (math::cos(a), math::sin(a))
        };
        // ...bent by the solid edges, which repel it the closer it gets.
        let margin = EDGE_FRACTION * self.work_w;
        let body = self.craft.body_at(self.craft.pos);
        let mut edges = (0f32, 0f32);
        for (axis, side) in [(Axis::X, -1.), (Axis::X, 1.), (Axis::Y, -1.), (Axis::Y, 1.)] {
            let gap = self.craft.travel.area.gap(body, axis, side * margin);
            if gap < margin {
                let near = 1.0 - gap / margin;
                let k = near * near * 2.2 * -side;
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
        let urgency =
            (math::exp(EXP_STEEPNESS * closeness) - 1.0) / (math::exp(EXP_STEEPNESS) - 1.0);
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
    /// Seconds since the press, as every time here.
    born: f64,
    life: f32,
    /// Random phase for bubble wobble.
    seed: f32,
}

action_plugin::plugin!(CatchMe);

pub struct CatchMe {
    escape: Escape,
    /// Times the normal escape speed.
    speed: f32,
    max_fps: u32,
    calm_since: Option<f64>,
    facing_right: bool,
    run_phase: f32,
    last_emit: f64,
    particles: Vec<Particle>,
}

fn rand_range(rng: &mut Rng, lo: f32, hi: f32) -> f32 {
    lo + rng.f32() * (hi - lo)
}

impl CatchMe {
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
    fn emit(&mut self, effect: Thruster, now: f64) {
        let intensity = self.escape.intensity;
        if intensity < 0.015 || now - self.last_emit < 0.01 {
            return;
        }
        self.last_emit = now;
        let sf = self.escape.craft.sf;
        let vel = self.escape.craft.vel;
        let (nozzle, exhaust) = self.nozzle();
        let i = intensity.sqrt();
        let rng = &mut self.escape.rng;
        let (count, spread) = match effect {
            Thruster::Gas => (2 + (i * 3.0) as usize, 0.16),
            Thruster::Fire => (1 + (i * 3.0) as usize, 0.35),
            Thruster::Bubbles => (usize::from(rng.f32() < 0.35 + 0.6 * i), 0.35),
        };
        for _ in 0..count {
            let a = rand_range(rng, -spread, spread);
            let dir = (
                exhaust.0 * math::cos(a) - exhaust.1 * math::sin(a),
                exhaust.0 * math::sin(a) + exhaust.1 * math::cos(a),
            );
            let (speed, size, life) = match effect {
                Thruster::Gas => (
                    rand_range(rng, 450., 1100.) * sf * (0.35 + 0.65 * i),
                    rand_range(rng, 5., 9.) * sf * (0.6 + 0.6 * i),
                    rand_range(rng, 0.22, 0.5),
                ),
                Thruster::Fire => (
                    rand_range(rng, 250., 650.) * sf * (0.4 + i),
                    rand_range(rng, 10., 18.) * sf * (0.5 + 1.4 * i),
                    rand_range(rng, 0.18, 0.38),
                ),
                Thruster::Bubbles => (
                    rand_range(rng, 80., 260.) * sf * (0.4 + i),
                    rand_range(rng, 6., 14.) * sf * (0.6 + 1.0 * i),
                    rand_range(rng, 0.7, 1.3),
                ),
            };
            self.particles.push(Particle {
                x: nozzle.0 + rand_range(rng, -3., 3.) * sf,
                y: nozzle.1 + rand_range(rng, -3., 3.) * sf,
                vx: dir.0 * speed + vel.0 * 0.25,
                vy: dir.1 * speed + vel.1 * 0.25,
                size,
                born: now,
                life,
                seed: rng.f32() * 10.,
            });
        }
        // Now and then, a tiny puff out of one side, as if trimming the turn.
        if effect == Thruster::Gas && rng.f32() < 0.10 {
            let side = if rng.bool() { 1. } else { -1. };
            let out = (-exhaust.1 * side, exhaust.0 * side);
            let (l, t, r, b) = self.escape.craft.body;
            let c = self.escape.craft.center();
            for _ in 0..4 {
                let speed = rand_range(rng, 120., 320.) * sf;
                self.particles.push(Particle {
                    x: c.0 + out.0 * (r - l) * 0.42,
                    y: c.1 + out.1 * (b - t) * 0.42,
                    vx: out.0 * speed + rand_range(rng, -30., 30.) * sf + vel.0 * 0.25,
                    vy: out.1 * speed + rand_range(rng, -30., 30.) * sf + vel.1 * 0.25,
                    size: rand_range(rng, 3., 5.) * sf,
                    born: now,
                    life: rand_range(rng, 0.15, 0.3),
                    seed: 0.,
                });
            }
        }
    }

    fn update_particles(&mut self, effect: Thruster, dt: f32, now: f64) {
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
                    let t = age(now, p.born);
                    p.vx += math::sin(t * 9. + p.seed) * 120. * sf * dt; // wobble
                }
            }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
        }
        self.particles.retain(|p| age(now, p.born) < p.life);
    }

    /// What it plays: the action, and how far it is.
    fn pose(&self, now: f64) -> (&'static str, f64) {
        if self.escape.propulsion == Thruster::Gas {
            return ("stalked_thrusters", now);
        }
        if len(self.escape.craft.vel) < 250. * self.escape.craft.sf {
            // Escaping slowly (default: waving).
            return ("stalked_annoyed", now);
        }
        // Escaping fast (default: the running rows), cycling with speed.
        let action = if self.facing_right {
            "stalked_escape_right"
        } else {
            "stalked_escape_left"
        };
        (action, self.run_phase.into())
    }

    fn step_at(&self, now: f64, end: Option<End>) -> Step {
        let (action, progress) = self.pose(now);
        Step {
            end,
            ..Step::at(&self.escape.craft, action, progress)
        }
    }
}

/// Seconds from `born` to `now`.
fn age(now: f64, born: f64) -> f32 {
    (now - born) as f32
}

impl Interaction for CatchMe {
    fn start(start: Start) -> Self {
        let propulsion = match start.settings.choice("propulsion") {
            "fire" => Thruster::Fire,
            "bubbles" => Thruster::Bubbles,
            _ => Thruster::Gas,
        };
        Self {
            escape: Escape::new(start.craft(), propulsion, start.rng()),
            speed: start.settings.number("speed") / 100.,
            max_fps: start.max_fps,
            calm_since: None,
            facing_right: true,
            run_phase: 0.,
            last_emit: 0.,
            particles: Vec::new(),
        }
    }

    fn tick(&mut self, input: &Input) -> Step {
        let (now, dt) = (input.time, input.dt);
        let steps = (dt / 0.004).ceil().max(1.0) as usize;
        for _ in 0..steps {
            self.escape
                .step(dt / steps as f32, input.cursor, self.speed);
        }

        // Pose: run cycle facing the direction of travel when moving fast.
        let (vel, sf) = (self.escape.craft.vel, self.escape.craft.sf);
        if vel.0 > 60. * sf {
            self.facing_right = true;
        } else if vel.0 < -60. * sf {
            self.facing_right = false;
        }
        let mut fps = (len(vel) / (110. * sf)).clamp(4., 22.);
        if self.max_fps > 0 {
            fps = fps.min(self.max_fps as f32);
        }
        self.run_phase += fps * dt;

        let effect = self.escape.propulsion;
        self.emit(effect, now);
        self.update_particles(effect, dt, now);

        // Over when it has calmly stopped away from the cursor.
        match (self.escape.calm(), self.calm_since) {
            (true, None) => self.calm_since = Some(now),
            (true, Some(t)) if now - t > CALM_FOR && self.particles.is_empty() => {
                return self.step_at(now, Some(End::Rest));
            }
            (false, _) => self.calm_since = None,
            _ => {}
        }
        self.step_at(now, None)
    }

    fn draw(&self, now: f64, scale: f32, out: &mut Drawing) {
        for p in &self.particles {
            let t = (age(now, p.born) / p.life).clamp(0., 1.);
            match self.escape.propulsion {
                Thruster::Gas => {
                    // Dense and bright at the nozzle, then wide and thin.
                    let size = p.size * (1.0 + 3.6 * t);
                    let alpha = 0.55 * (1.0 - t) * (1.0 - t);
                    let color = hsla(0.56, 0.35, 0.96, alpha);
                    let glow = hsla(0.56, 0.45, 0.88, alpha * 0.7);
                    out.circle(Circle::puff(p.x, p.y, size, color, glow));
                }
                Thruster::Fire => {
                    // White-yellow core -> orange -> dark red, shrinking and fading.
                    let size = p.size * (1.0 - 0.55 * t);
                    let hue = 0.15 - 0.15 * t;
                    let light = 0.85 - 0.45 * t;
                    let alpha = math::powf(1.0 - t, 1.4);
                    out.circle(Circle {
                        x: p.x,
                        y: p.y,
                        size,
                        fill: hsla(hue, 1.0, light, alpha * 0.9),
                        glow: hsla(0.07, 1.0, 0.55, alpha * 0.8),
                        blur: size * 0.9,
                        spread: size * 0.1,
                        ..Circle::default()
                    });
                }
                Thruster::Bubbles => {
                    let size = p.size * (1.0 + 0.5 * t);
                    // Pop: fade out quickly at the very end.
                    let alpha = if t > 0.85 { (1.0 - t) / 0.15 } else { 1.0 };
                    let border = 1.5 * scale;
                    out.circle(Circle {
                        x: p.x,
                        y: p.y,
                        size,
                        fill: hsla(0.55, 0.7, 0.85, 0.12 * alpha),
                        border,
                        border_color: hsla(0.55, 0.75, 0.82, 0.85 * alpha),
                        ..Circle::default()
                    });
                    // Little highlight, towards the top left.
                    let shine = (size * 0.22).max(2. * scale);
                    out.circle(Circle {
                        x: p.x - size / 2. + border + size * 0.2 + shine / 2.,
                        y: p.y - size / 2. + border + size * 0.18 + shine / 2.,
                        size: shine,
                        fill: hsla(0., 0., 1., 0.8 * alpha),
                        ..Circle::default()
                    });
                }
            }
        }

        // Rocket glow at the nozzle, sized by the thrust.
        let intensity = self.escape.intensity;
        if self.escape.propulsion == Thruster::Fire && intensity > 0.02 {
            let (n, _) = self.nozzle();
            let size = (14. + 30. * intensity.sqrt()) * scale;
            out.circle(Circle {
                x: n.0,
                y: n.1,
                size,
                fill: hsla(0.13, 1.0, 0.8, 0.85),
                glow: hsla(0.08, 1.0, 0.55, 0.9),
                blur: size,
                spread: size * 0.2,
                ..Circle::default()
            });
        }
        out.assistant();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pet_space::FlightRange;
    use pet_space::monitors::PetShape;
    use pet_space::monitors::testing::owner;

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
        Escape::new(
            Craft::new(travel, PET, rect, 1.0),
            propulsion,
            Rng::with_seed(3),
        )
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
            if calm > CALM_FOR as f32 {
                return true;
            }
        }
        false
    }

    #[test]
    fn it_never_stays_stuck_in_a_corner() {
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
