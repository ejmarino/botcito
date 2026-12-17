//! Gaze: when and where a pet with codex-pet v2 look poses looks at the mouse.
//!
//! Pure logic with no gpui or Win32 types, so it can be tested with synthetic
//! times and positions. The pet window feeds it one cursor sample per tick
//! while gaze is allowed, and stops calling it (or resets it) otherwise.

use std::time::{Duration, Instant};

/// The mouse must keep moving this long before the pet starts following it.
pub const START_AFTER: Duration = Duration::from_millis(600);
/// The pet stops following after the mouse has been still this long.
pub const STOP_AFTER: Duration = Duration::from_millis(2000);
/// Smaller moves between two samples (physical px, Chebyshev distance) are jitter.
pub const MOVE_EPS: i32 = 3;
/// Pauses up to this long do not break a continuous movement.
pub const STREAK_GAP: Duration = Duration::from_millis(150);
/// Slack for the sampling period: a 150 ms pause can separate two moving
/// samples by up to 150 ms plus one tick.
const SAMPLE_SLACK: Duration = Duration::from_millis(40);
/// Extra degrees past a pose boundary before switching to the next pose.
pub const HYSTERESIS: f32 = 4.0;
/// The shown pose turns one step (22.5°) at most this often.
/// Default turning step; a pet's `gaze` recipe may change it.
pub const DEFAULT_STEP: Duration = Duration::from_millis(50);

const DIRS: usize = 16;
const STEP_DEG: f32 = 360.0 / DIRS as f32;

/// What the pet shows while following.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pose {
    /// Pointer in the deadzone: the normal idle face, looking at the viewer.
    Idle,
    /// Look direction 0..16 (0 = up, clockwise, 22.5° apart).
    Dir(usize),
}

/// Screen rectangle `(x0, y0, x1, y1)`, end exclusive, physical pixels.
pub type Area = (i32, i32, i32, i32);

#[derive(Debug, Default)]
pub struct Tracker {
    last_pos: Option<(i32, i32)>,
    /// Start of the current movement streak (not following yet).
    streak_start: Option<Instant>,
    /// Time of the latest moving sample.
    last_move: Option<Instant>,
    following: bool,
    target: Option<Pose>,
    shown: Option<Pose>,
    last_step: Option<Instant>,
    /// Time per turning step (the pet's `gaze` recipe); `None` = `DEFAULT_STEP`.
    step: Option<Duration>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets everything: following needs a new streak of movement.
    pub fn reset(&mut self) {
        *self = Self {
            step: self.step,
            ..Self::default()
        };
    }

    /// Sets the time per 22.5° turning step.
    pub fn set_step(&mut self, step: Duration) {
        self.step = Some(step);
    }

    fn step(&self) -> Duration {
        self.step.unwrap_or(DEFAULT_STEP)
    }

    /// Whether the pet is following the mouse right now.
    pub fn following(&self) -> bool {
        self.following
    }

    /// The pose to show, or `None` while not following.
    pub fn pose(&self) -> Option<Pose> {
        if self.following { self.shown } else { None }
    }

    /// Feeds one cursor sample. `eye` is the pet's head in screen pixels and
    /// `deadzone` the area around the pet where it shows its idle face.
    ///
    /// Not calling this for a while (a one-shot animation) keeps the state: on
    /// the next call, a cursor that moved meanwhile counts as movement now.
    pub fn update(&mut self, now: Instant, cursor: (i32, i32), eye: (f32, f32), deadzone: Area) {
        let moved = self
            .last_pos
            .is_some_and(|(x, y)| (cursor.0 - x).abs().max((cursor.1 - y).abs()) >= MOVE_EPS);
        self.last_pos = Some(cursor);
        let since_move = self.last_move.map(|t| now.saturating_duration_since(t));
        if moved {
            if !self.following {
                let continues = self.streak_start.is_some()
                    && since_move.is_some_and(|d| d <= STREAK_GAP + SAMPLE_SLACK);
                if !continues {
                    self.streak_start = Some(now);
                }
            }
            self.last_move = Some(now);
            if let Some(s) = self.streak_start
                && !self.following
                && now.saturating_duration_since(s) > START_AFTER
            {
                self.following = true;
                self.streak_start = None;
            }
        } else if self.following {
            if since_move.is_none_or(|d| d >= STOP_AFTER) {
                self.stop();
            }
        } else if since_move.is_none_or(|d| d > STREAK_GAP + SAMPLE_SLACK) {
            self.streak_start = None;
        }
        if self.following {
            self.aim(now, cursor, eye, deadzone);
        }
    }

    fn stop(&mut self) {
        self.following = false;
        self.streak_start = None;
        self.target = None;
        self.shown = None;
        self.last_step = None;
    }

    fn aim(&mut self, now: Instant, cursor: (i32, i32), eye: (f32, f32), deadzone: Area) {
        let (x0, y0, x1, y1) = deadzone;
        let inside = cursor.0 >= x0 && cursor.0 < x1 && cursor.1 >= y0 && cursor.1 < y1;
        let target = if inside {
            Pose::Idle
        } else {
            let angle = angle_deg(eye, cursor);
            Pose::Dir(match self.target {
                Some(Pose::Dir(t))
                    if ang_dist(angle, t as f32 * STEP_DEG) <= STEP_DEG / 2.0 + HYSTERESIS =>
                {
                    t
                }
                _ => nearest_dir(angle),
            })
        };
        self.target = Some(target);
        self.shown = Some(match (self.shown, target) {
            (Some(Pose::Dir(a)), Pose::Dir(b)) if a != b => {
                if self
                    .last_step
                    .is_some_and(|t| now.saturating_duration_since(t) < self.step())
                {
                    Pose::Dir(a)
                } else {
                    self.last_step = Some(now);
                    Pose::Dir(step_towards(a, b))
                }
            }
            // From the idle face to a direction and back: a direct switch.
            _ => {
                if self.shown != Some(target) {
                    self.last_step = Some(now);
                }
                target
            }
        });
    }
}

/// Direction from `eye` to `p` in degrees, 0 = up, clockwise, in [0, 360).
pub fn angle_deg(eye: (f32, f32), p: (i32, i32)) -> f32 {
    let dx = p.0 as f32 - eye.0;
    let dy = p.1 as f32 - eye.1;
    dx.atan2(-dy).to_degrees().rem_euclid(360.0)
}

/// The closest of the 16 directions to `angle`.
pub fn nearest_dir(angle: f32) -> usize {
    (angle / STEP_DEG).round() as usize % DIRS
}

fn ang_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// One step from `a` towards `b`, the short way round.
pub fn step_towards(a: usize, b: usize) -> usize {
    let fwd = (b + DIRS - a) % DIRS;
    if fwd == 0 {
        a
    } else if fwd <= DIRS / 2 {
        (a + 1) % DIRS
    } else {
        (a + DIRS - 1) % DIRS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: (f32, f32) = (1000.0, 1000.0);
    /// The pet's window, grown: cursor inside means idle face.
    const DZ: Area = (900, 900, 1100, 1150);
    const TICK: Duration = Duration::from_millis(33);

    /// Moves the cursor right by 10 px every tick for `dur`, far from the pet.
    fn move_for(t: &mut Tracker, now: &mut Instant, pos: &mut (i32, i32), dur: Duration) {
        let end = *now + dur;
        while *now < end {
            *now += TICK;
            pos.0 += 10;
            t.update(*now, *pos, EYE, DZ);
        }
    }

    fn still_for(t: &mut Tracker, now: &mut Instant, pos: (i32, i32), dur: Duration) {
        let end = *now + dur;
        while *now < end {
            *now += TICK;
            t.update(*now, pos, EYE, DZ);
        }
    }

    fn start() -> (Tracker, Instant, (i32, i32)) {
        let mut t = Tracker::new();
        let now = Instant::now();
        let pos = (1500, 1000);
        t.update(now, pos, EYE, DZ);
        (t, now, pos)
    }

    #[test]
    fn short_flick_does_not_start() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(300));
        still_for(&mut t, &mut now, pos, Duration::from_millis(500));
        assert!(!t.following());
        assert_eq!(t.pose(), None);
    }

    #[test]
    fn sustained_movement_starts() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(500));
        assert!(!t.following());
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(200));
        assert!(t.following());
        assert_eq!(t.pose(), Some(Pose::Dir(4)));
    }

    #[test]
    fn short_gap_keeps_the_streak_and_long_gap_breaks_it() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(400));
        still_for(&mut t, &mut now, pos, Duration::from_millis(120));
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(250));
        assert!(t.following(), "a 120 ms pause is part of the same movement");

        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(400));
        still_for(&mut t, &mut now, pos, Duration::from_millis(300));
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(400));
        assert!(!t.following(), "a 300 ms pause starts a new streak");
    }

    #[test]
    fn jitter_is_ignored() {
        let (mut t, mut now, pos) = start();
        for i in 0..40 {
            now += TICK;
            t.update(now, (pos.0 + i % 2 * 2, pos.1), EYE, DZ);
        }
        assert!(!t.following());
    }

    #[test]
    fn two_seconds_still_stops_and_one_second_does_not() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(700));
        still_for(&mut t, &mut now, pos, Duration::from_millis(1000));
        assert!(t.following());
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(100));
        assert!(t.following(), "moving again keeps following at once");
        still_for(&mut t, &mut now, pos, Duration::from_millis(2050));
        assert!(!t.following());
        assert_eq!(t.pose(), None);
    }

    #[test]
    fn not_sampled_during_a_one_shot_keeps_following_if_the_mouse_moved() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(700));
        // A 1.4 s wave: no samples, the mouse moves meanwhile.
        now += Duration::from_millis(1400);
        pos.0 += 200;
        t.update(now, pos, EYE, DZ);
        assert!(t.following());
        // Same, but the mouse stayed put for 2+ s.
        now += Duration::from_millis(2100);
        t.update(now, pos, EYE, DZ);
        assert!(!t.following());
    }

    #[test]
    fn reset_needs_a_new_streak() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(700));
        t.reset();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(300));
        assert!(!t.following());
    }

    #[test]
    fn angles_map_to_directions() {
        assert_eq!(nearest_dir(angle_deg(EYE, (1500, 1000))), 4); // right
        assert_eq!(nearest_dir(angle_deg(EYE, (1000, 500))), 0); // up
        assert_eq!(nearest_dir(angle_deg(EYE, (1000, 1500))), 8); // down
        assert_eq!(nearest_dir(angle_deg(EYE, (500, 1000))), 12); // left
        assert_eq!(nearest_dir(angle_deg(EYE, (1500, 500))), 2); // up-right
        assert_eq!(nearest_dir(angle_deg(EYE, (999, 400))), 0); // just left of up
    }

    #[test]
    fn deadzone_shows_the_idle_face() {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(700));
        now += TICK;
        t.update(now, (1000, 1100), EYE, DZ);
        assert_eq!(t.pose(), Some(Pose::Idle));
        now += TICK;
        t.update(now, (1500, 1000), EYE, DZ);
        assert_eq!(
            t.pose(),
            Some(Pose::Dir(4)),
            "idle to a direction is direct"
        );
    }

    /// Follows at a pointer, starting from right (dir 4).
    fn following_right() -> (Tracker, Instant) {
        let (mut t, mut now, mut pos) = start();
        move_for(&mut t, &mut now, &mut pos, Duration::from_millis(700));
        now += Duration::from_millis(200);
        t.update(now, (2000, 1000), EYE, DZ);
        assert_eq!(t.pose(), Some(Pose::Dir(4)));
        (t, now)
    }

    /// A point at `deg` (0 up, clockwise) 500 px from the eye.
    fn at(deg: f32) -> (i32, i32) {
        let r = deg.to_radians();
        (
            (EYE.0 + 500.0 * r.sin()).round() as i32,
            (EYE.1 - 500.0 * r.cos()).round() as i32,
        )
    }

    #[test]
    fn hysteresis_avoids_flicker_on_a_boundary() {
        let (mut t, mut now) = following_right();
        // Boundary between 4 (90°) and 5 (112.5°) is 101.25°.
        for deg in [102.0, 100.5, 103.0, 101.0, 104.5] {
            now += Duration::from_millis(100);
            t.update(now, at(deg), EYE, DZ);
            assert_eq!(t.pose(), Some(Pose::Dir(4)), "{deg}°");
        }
        now += Duration::from_millis(100);
        t.update(now, at(106.0), EYE, DZ);
        assert_eq!(t.pose(), Some(Pose::Dir(5)));
    }

    #[test]
    fn turning_passes_through_each_pose_at_most_every_50_ms() {
        let (mut t, mut now) = following_right();
        // Up (0) is 4 steps away counter-clockwise.
        let mut seen = vec![4];
        let mut last_change: Option<Instant> = None;
        for _ in 0..40 {
            now += Duration::from_millis(10);
            t.update(now, at(0.0), EYE, DZ);
            let Some(Pose::Dir(d)) = t.pose() else {
                panic!()
            };
            if d != *seen.last().unwrap() {
                if let Some(prev) = last_change {
                    assert!(now - prev >= DEFAULT_STEP);
                }
                last_change = Some(now);
                seen.push(d);
            }
        }
        assert_eq!(seen, vec![4, 3, 2, 1, 0]);
    }

    #[test]
    fn step_goes_the_short_way_round() {
        assert_eq!(step_towards(0, 8), 1);
        assert_eq!(step_towards(1, 15), 0);
        assert_eq!(step_towards(0, 15), 15);
        assert_eq!(step_towards(14, 2), 15);
        assert_eq!(step_towards(5, 5), 5);
        // From up to down takes 8 steps.
        let (mut d, mut n) = (0, 0);
        while d != 8 {
            d = step_towards(d, 8);
            n += 1;
        }
        assert_eq!(n, 8);
    }
}
