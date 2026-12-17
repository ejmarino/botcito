//! Animation recipes: which row, frames and timings each Botcito action plays.
//!
//! Every animation is a `Recipe`. The built-in defaults reproduce Botcito's
//! behaviour; a pet can override any action with an optional `animations.json`
//! (see `docs/pet-recipes.md`).

use crate::pet::row;
use std::time::Duration;

/// A frame: column of the recipe's row and how long it shows (ms).
pub type Frame = (usize, u64);

/// Everything Botcito makes a pet do, except the gaze (see `Gaze`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Rest,
    Blink,
    Wave,
    Wake,
    FallAsleep,
    Sleep,
    Stir,
    DragRight,
    DragLeft,
    WalkRight,
    WalkLeft,
    ChatTyping,
    ChatRunning,
    ChatFailed,
    SlingshotAim,
    SlingshotFlightRight,
    SlingshotFlightLeft,
    SlingshotLanded,
    StalkedAnnoyed,
    StalkedEscapeRight,
    StalkedEscapeLeft,
}

impl Action {
    pub const ALL: [Action; 21] = [
        Action::Rest,
        Action::Blink,
        Action::Wave,
        Action::Wake,
        Action::FallAsleep,
        Action::Sleep,
        Action::Stir,
        Action::DragRight,
        Action::DragLeft,
        Action::WalkRight,
        Action::WalkLeft,
        Action::ChatTyping,
        Action::ChatRunning,
        Action::ChatFailed,
        Action::SlingshotAim,
        Action::SlingshotFlightRight,
        Action::SlingshotFlightLeft,
        Action::SlingshotLanded,
        Action::StalkedAnnoyed,
        Action::StalkedEscapeRight,
        Action::StalkedEscapeLeft,
    ];

    /// Name used in `animations.json`.
    pub fn name(self) -> &'static str {
        match self {
            Action::Rest => "rest",
            Action::Blink => "blink",
            Action::Wave => "wave",
            Action::Wake => "wake",
            Action::FallAsleep => "fall_asleep",
            Action::Sleep => "sleep",
            Action::Stir => "stir",
            Action::DragRight => "drag_right",
            Action::DragLeft => "drag_left",
            Action::WalkRight => "walk_right",
            Action::WalkLeft => "walk_left",
            Action::ChatTyping => "chat_typing",
            Action::ChatRunning => "chat_running",
            Action::ChatFailed => "chat_failed",
            Action::SlingshotAim => "slingshot_aim",
            Action::SlingshotFlightRight => "slingshot_flight_right",
            Action::SlingshotFlightLeft => "slingshot_flight_left",
            Action::SlingshotLanded => "slingshot_landed",
            Action::StalkedAnnoyed => "stalked_annoyed",
            Action::StalkedEscapeRight => "stalked_escape_right",
            Action::StalkedEscapeLeft => "stalked_escape_left",
        }
    }

    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == name)
    }

    /// Frames advance with distance or speed, not time: only their order counts.
    pub fn speed_driven(self) -> bool {
        matches!(
            self,
            Action::DragRight
                | Action::DragLeft
                | Action::SlingshotFlightRight
                | Action::SlingshotFlightLeft
                | Action::StalkedEscapeRight
                | Action::StalkedEscapeLeft
        )
    }

    /// Whether Botcito ever asks this action to end (so an outro can play).
    pub fn has_end(self) -> bool {
        self == Action::ChatTyping
    }

    fn index(self) -> usize {
        Action::ALL.iter().position(|a| *a == self).unwrap_or(0)
    }
}

/// How one action plays: `intro` once, then `loop` while the action lasts,
/// then `outro` once when the action is asked to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub row: usize,
    pub intro: Vec<Frame>,
    pub looped: Vec<Frame>,
    pub outro: Vec<Frame>,
    /// Without a loop: keep the last frame instead of finishing.
    pub hold: bool,
}

fn total(frames: &[Frame]) -> u64 {
    frames.iter().map(|f| f.1).sum()
}

/// The frame of `frames` at `t` ms into them (`t` < total).
fn pick(frames: &[Frame], mut t: u64) -> usize {
    for (col, ms) in frames {
        if t < *ms {
            return *col;
        }
        t -= ms;
    }
    frames.last().map_or(0, |f| f.0)
}

impl Recipe {
    fn new(row: usize, intro: &[Frame], looped: &[Frame]) -> Recipe {
        Recipe {
            row,
            intro: intro.to_vec(),
            looped: looped.to_vec(),
            outro: Vec::new(),
            hold: false,
        }
    }

    /// Column to show `elapsed` after the action started, and whether it has
    /// finished. `end` is how long after the start the action was asked to
    /// end (an outro then plays), if it was.
    pub fn frame(&self, elapsed: Duration, end: Option<Duration>) -> (usize, bool) {
        let t = elapsed.as_millis() as u64;
        if let Some(e) = end.map(|e| e.as_millis() as u64)
            && e <= t
        {
            let u = t - e;
            if u < total(&self.outro) {
                return (pick(&self.outro, u), false);
            }
            let last = self
                .outro
                .last()
                .or(self.looped.last())
                .or(self.intro.last())
                .map_or(0, |f| f.0);
            return (last, true);
        }
        let intro = total(&self.intro);
        if t < intro {
            return (pick(&self.intro, t), false);
        }
        if !self.looped.is_empty() {
            let lt = total(&self.looped).max(1);
            return (pick(&self.looped, (t - intro) % lt), false);
        }
        let last = self.intro.last().map_or(0, |f| f.0);
        (last, !self.hold)
    }

    /// The `i`-th frame of a speed-driven cycle (wraps around).
    pub fn cycle(&self, i: usize) -> usize {
        let frames = if self.looped.is_empty() {
            &self.intro
        } else {
            &self.looped
        };
        frames.get(i % frames.len().max(1)).map_or(0, |f| f.0)
    }
}

/// Settings of the gaze (following the mouse with the look poses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gaze {
    /// Time per 22.5° turning step.
    pub step_ms: u64,
    /// `(row, col)` shown when the pointer is on or near the pet.
    pub deadzone: (usize, usize),
}

impl Default for Gaze {
    fn default() -> Self {
        Gaze {
            step_ms: 50,
            deadzone: (row::IDLE, 0),
        }
    }
}

/// Guide timing: `n` frames of `each` ms, the last one `last` ms.
fn guide(n: usize, each: u64, last: u64) -> Vec<Frame> {
    (0..n)
        .map(|c| (c, if c + 1 == n { last } else { each }))
        .collect()
}

/// Built-in default for `action`. `has_look`: the pet has the v2 look poses,
/// so it sleeps on its waiting row (drawn as falling asleep in v2 Otto and
/// Gesia); v1 pets sleep on part of the failed row.
pub fn default_recipe(action: Action, has_look: bool) -> Recipe {
    let speed = |r| Recipe::new(r, &[], &(0..8).map(|c| (c, 0)).collect::<Vec<_>>());
    match action {
        Action::Rest => Recipe::new(row::IDLE, &[], &[(0, 1000)]),
        Action::Blink => Recipe::new(
            row::IDLE,
            &[(0, 280), (1, 110), (2, 110), (3, 140), (4, 140), (5, 320)],
            &[],
        ),
        Action::Wave => {
            let once = guide(4, 140, 280);
            Recipe::new(row::WAVING, &[once.clone(), once].concat(), &[])
        }
        Action::Wake => Recipe::new(row::JUMPING, &guide(5, 140, 280), &[]),
        Action::FallAsleep if has_look => {
            Recipe::new(row::WAITING, &[(0, 500), (1, 500), (2, 500)], &[])
        }
        Action::FallAsleep => Recipe::new(
            row::FAILED,
            &[(0, 260), (1, 260), (2, 300), (3, 360), (4, 500)],
            &[],
        ),
        Action::Sleep if has_look => {
            Recipe::new(row::WAITING, &[], &[(3, 1200), (4, 1200), (5, 1600)])
        }
        Action::Sleep => Recipe::new(row::FAILED, &[], &[(4, 1200), (5, 1200)]),
        Action::Stir if has_look => Recipe::new(row::WAITING, &[(2, 250), (1, 250), (0, 250)], &[]),
        Action::Stir => Recipe::new(
            row::FAILED,
            &[(4, 500), (3, 360), (2, 300), (1, 260), (0, 260)],
            &[],
        ),
        Action::DragRight | Action::SlingshotFlightRight | Action::StalkedEscapeRight => {
            speed(row::RUNNING_RIGHT)
        }
        Action::DragLeft | Action::SlingshotFlightLeft | Action::StalkedEscapeLeft => {
            speed(row::RUNNING_LEFT)
        }
        Action::WalkRight => Recipe::new(row::RUNNING_RIGHT, &[], &guide(8, 120, 220)),
        Action::WalkLeft => Recipe::new(row::RUNNING_LEFT, &[], &guide(8, 120, 220)),
        Action::ChatTyping => Recipe {
            // Taking notes on the tablet (cols 0-2, ping-pong), then the
            // "done" frames once when the user stops typing.
            outro: vec![(3, 150), (4, 150), (5, 280)],
            ..Recipe::new(row::REVIEW, &[], &[(0, 150), (1, 150), (2, 150), (1, 150)])
        },
        Action::ChatRunning => Recipe::new(row::RUNNING, &[], &guide(6, 120, 220)),
        Action::ChatFailed => Recipe::new(row::FAILED, &guide(8, 140, 240), &[]),
        Action::SlingshotAim | Action::StalkedAnnoyed => {
            Recipe::new(row::WAVING, &[], &guide(4, 140, 280))
        }
        Action::SlingshotLanded => Recipe {
            hold: true,
            ..Recipe::new(row::FAILED, &[(5, 700)], &[])
        },
    }
}

/// The recipes a pet plays, after layering its files over the defaults.
#[derive(Debug, Clone)]
pub struct Recipes {
    by_action: Vec<Recipe>,
    pub gaze: Gaze,
    /// Problems found in the pet's recipe files, for Options.
    pub warnings: Vec<String>,
}

impl Recipes {
    pub fn defaults(has_look: bool) -> Recipes {
        Recipes {
            by_action: Action::ALL
                .iter()
                .map(|a| default_recipe(*a, has_look))
                .collect(),
            gaze: Gaze::default(),
            warnings: Vec::new(),
        }
    }

    pub fn get(&self, action: Action) -> &Recipe {
        &self.by_action[action.index()]
    }

    pub(crate) fn set(&mut self, action: Action, recipe: Recipe) {
        self.by_action[action.index()] = recipe;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn r(intro: &[Frame], looped: &[Frame], outro: &[Frame], hold: bool) -> Recipe {
        Recipe {
            row: 0,
            intro: intro.to_vec(),
            looped: looped.to_vec(),
            outro: outro.to_vec(),
            hold,
        }
    }

    #[test]
    fn intro_then_loop() {
        let rc = r(&[(0, 100)], &[(3, 50), (4, 50)], &[], false);
        assert_eq!(rc.frame(ms(0), None), (0, false));
        assert_eq!(rc.frame(ms(99), None), (0, false));
        assert_eq!(rc.frame(ms(100), None), (3, false));
        assert_eq!(rc.frame(ms(150), None), (4, false));
        assert_eq!(rc.frame(ms(200), None), (3, false));
        assert_eq!(rc.frame(ms(10_000), None).1, false);
    }

    #[test]
    fn one_shot_ends_and_hold_keeps_the_last_frame() {
        let once = r(&[(1, 100), (2, 100)], &[], &[], false);
        assert_eq!(once.frame(ms(150), None), (2, false));
        assert_eq!(once.frame(ms(200), None), (2, true));
        let held = r(&[(5, 700)], &[], &[], true);
        assert_eq!(held.frame(ms(5000), None), (5, false));
    }

    #[test]
    fn outro_plays_after_the_end_request_then_finishes() {
        let rc = r(&[], &[(0, 150), (1, 150)], &[(3, 100), (4, 100)], false);
        // End requested 1 s in: the outro starts there.
        assert_eq!(rc.frame(ms(999), Some(ms(1000))), (0, false));
        assert_eq!(rc.frame(ms(1000), Some(ms(1000))), (3, false));
        assert_eq!(rc.frame(ms(1150), Some(ms(1000))), (4, false));
        assert_eq!(rc.frame(ms(1200), Some(ms(1000))), (4, true));
        // Without an outro, the end request finishes at once.
        let plain = r(&[], &[(0, 150)], &[], false);
        assert_eq!(plain.frame(ms(500), Some(ms(400))).1, true);
    }

    #[test]
    fn continuing_during_the_outro_restarts_the_loop() {
        // The chat restarts the action (a new start, no end request).
        let rc = default_recipe(Action::ChatTyping, true);
        assert_eq!(rc.frame(ms(0), None), (0, false));
        assert_eq!(rc.frame(ms(450), None), (1, false));
    }

    #[test]
    fn cycle_wraps() {
        let rc = default_recipe(Action::DragRight, true);
        assert_eq!(rc.cycle(0), 0);
        assert_eq!(rc.cycle(7), 7);
        assert_eq!(rc.cycle(9), 1);
    }

    #[test]
    fn names_round_trip() {
        for a in Action::ALL {
            assert_eq!(Action::from_name(a.name()), Some(a));
        }
        assert_eq!(Action::from_name("dance"), None);
    }

    /// Defaults equal the tables Botcito used before recipes.
    #[test]
    fn defaults_match_the_previous_tables() {
        use crate::pet_view::{Anim, seq_for};
        let pairs = [
            (Anim::Rest, Action::Rest),
            (Anim::Blink, Action::Blink),
            (Anim::Wave, Action::Wave),
            (Anim::Wake, Action::Wake),
            (Anim::FallAsleep, Action::FallAsleep),
            (Anim::Sleep, Action::Sleep),
            (Anim::Stir, Action::Stir),
            (Anim::DragRight, Action::WalkRight),
            (Anim::DragLeft, Action::WalkLeft),
            (Anim::Working, Action::ChatRunning),
            (Anim::Failed, Action::ChatFailed),
        ];
        for has_look in [false, true] {
            for (anim, action) in pairs {
                let s = seq_for(anim, has_look);
                let d = default_recipe(action, has_look);
                let frames = if s.looping { &d.looped } else { &d.intro };
                assert_eq!(d.row, s.row, "{action:?} {has_look}");
                assert_eq!(frames.as_slice(), s.frames, "{action:?} {has_look}");
                assert!(d.outro.is_empty() && !d.hold, "{action:?}");
            }
        }
        // Speed-driven actions: the running rows' 8 frames in order.
        for a in [
            Action::DragRight,
            Action::SlingshotFlightRight,
            Action::StalkedEscapeRight,
        ] {
            let d = default_recipe(a, true);
            assert_eq!(d.row, row::RUNNING_RIGHT);
            assert_eq!(
                (0..8).map(|i| d.cycle(i)).collect::<Vec<_>>(),
                (0..8).collect::<Vec<_>>()
            );
        }
        // Slingshot aim and stalked annoyed: the waving loop (140, last 280).
        let pet = crate::pet::Pet::bundled(crate::pet::DEFAULT_BUNDLED);
        for a in [Action::SlingshotAim, Action::StalkedAnnoyed] {
            let d = default_recipe(a, true);
            for t in [0, 139, 140, 420, 699, 700, 1500] {
                assert_eq!(d.frame(ms(t), None).0, pet.waving_col(ms(t)), "{a:?} {t}");
            }
        }
        // Slingshot landed: failed col 5, held.
        assert_eq!(
            default_recipe(Action::SlingshotLanded, true).frame(ms(9999), None),
            (5, false)
        );
        // Gaze: one step every 50 ms, idle face in the deadzone.
        assert_eq!(
            Gaze::default().step_ms,
            crate::gaze::STEP_EVERY.as_millis() as u64
        );
        assert_eq!(Gaze::default().deadzone, (row::IDLE, 0));
    }
}
