//! What Botcito keeps whatever an interaction answers: the assistant is always
//! drawn, in its size, in a place where it can be reached, and it all ends. See
//! design D3 of `openspec/changes/interaction-plugins`.

use super::Failure;
use crate::monitors::{Extent, PetShape, Travel};
use action_plugin::{Circle, Drawing, End, Input, Line, Shape, Start, Step};

/// Most shapes in a picture.
pub const MAX_SHAPES: usize = 2000;
/// How far out of the overlay the user may take it while holding it, logical px.
const HAND_SLACK: f32 = 600.;
/// Without moving for this long (seconds) and no button held, it is over.
const STILL: f64 = 30.;
/// Less than this is not moving, px.
const STILL_PX: f32 = 2.;
/// Limits for what is drawn, px. The overlay itself is never bigger.
const MAX_SIZE: f32 = 8192.;
const MAX_BLUR: f32 = 500.;

/// Follows an interaction from its start, and corrects or refuses each answer.
pub struct Guard {
    travel: Travel,
    shape: PetShape,
    /// The answer in use: always a good one.
    pub now: Step,
    /// Window and body size at the scale of `now`.
    pub win: (f32, f32),
    body: (f32, f32, f32, f32),
    /// The button of the press has not been released yet.
    held: bool,
    /// Where it was when it last moved, and when.
    still: ((f32, f32), f64),
}

impl Guard {
    pub fn new(start: &Start) -> Self {
        let craft = start.craft();
        Self {
            travel: start.travel.clone(),
            shape: PetShape {
                body: start.assistant.body,
                size: start.assistant.size,
            },
            now: Step {
                // Until the interaction says otherwise.
                in_hand: true,
                ..Step::at(&craft, "rest", 0.)
            },
            win: craft.win,
            body: craft.body,
            held: true,
            still: (craft.pos, 0.),
        }
    }

    /// The body where the assistant is now.
    pub fn body(&self) -> Extent {
        self.body_at(self.now.pos)
    }

    fn body_at(&self, (x, y): (f32, f32)) -> Extent {
        let (l, t, r, b) = self.body;
        Extent::new(l, t, r, b).moved(x, y)
    }

    /// Takes the answer to `input`. `known` tells whether an action exists.
    /// After a failure, `now` is still the last good answer.
    pub fn take(
        &mut self,
        input: &Input,
        step: Step,
        known: impl Fn(&str) -> bool,
    ) -> Result<(), Failure> {
        let to = match step.end {
            Some(End::WalkTo(x, y)) => (x, y),
            _ => (0., 0.),
        };
        if [step.pos.0, step.pos.1, to.0, to.1]
            .iter()
            .any(|v| !v.is_finite() || v.abs() > 1e7)
        {
            return Err(Failure::Answer("position"));
        }
        if step.scale != self.now.scale && !self.travel.scales().any(|s| s == step.scale) {
            return Err(Failure::Answer("scale"));
        }
        if !step.progress.is_finite() {
            return Err(Failure::Answer("progress"));
        }
        if !known(&step.action) {
            return Err(Failure::Action(step.action.chars().take(64).collect()));
        }

        self.held &= input.button;
        let in_hand = step.in_hand && self.held;
        if step.scale != self.now.scale {
            let (w, h) = self.shape.window(step.scale);
            self.win = (w as f32, h as f32);
            self.body = self.shape.body_in(self.win);
        }
        let pos = self.place(step.pos, step.scale, in_hand);

        let moved = (pos.0 - self.still.0.0).hypot(pos.1 - self.still.0.1) >= STILL_PX;
        if moved || input.button {
            self.still = (pos, input.time);
        }
        let over = input.time - self.still.1 > STILL;
        self.now = Step {
            pos,
            in_hand,
            end: step.end.or(over.then_some(End::Rest)),
            ..step
        };
        Ok(())
    }

    /// The closest place to `pos` where the assistant may be.
    fn place(&self, pos: (f32, f32), scale: f32, in_hand: bool) -> (f32, f32) {
        let body = self.body_at(pos);
        if in_hand {
            let (c, o, slack) = (body.center(), self.travel.overlay, HAND_SLACK * scale);
            let near = |v: f32, size: i32| v >= -slack && v <= size as f32 + slack;
            if near(c.0, o.w) && near(c.1, o.h) {
                return pos;
            }
        } else if self.travel.area.contains(body) {
            return pos;
        }
        match self.travel.area.nearest(body, |_| true) {
            Some(b) => (b.l - self.body.0, b.t - self.body.1),
            // It is too big to fit anywhere: at least its centre is inside.
            None => {
                let (x, y) = body.center();
                let inside = |r: &&Extent| x >= r.l && x <= r.r && y >= r.t && y <= r.b;
                if self.travel.area.rects.iter().any(|r| inside(&r)) {
                    return pos;
                }
                let clamp = |r: &Extent| (x.clamp(r.l, r.r), y.clamp(r.t, r.b));
                let far = |p: &(f32, f32)| (p.0 - x).powi(2) + (p.1 - y).powi(2);
                let best = self.travel.area.rects.iter().map(clamp);
                let best = best.min_by(|a, b| far(a).total_cmp(&far(b)));
                let (cx, cy) = best.unwrap_or((x, y));
                (pos.0 + cx - x, pos.1 + cy - y)
            }
        }
    }

    /// The drawing without anything that can't be drawn, and with the assistant.
    pub fn check_drawing(&self, mut d: Drawing) -> Result<Drawing, Failure> {
        if d.0.len() > MAX_SHAPES {
            return Err(Failure::Answer("shapes"));
        }
        let o = self.travel.overlay;
        // A big halo may reach in from outside.
        let reach = |v: f32, size: i32, r: f32| v >= -r && v <= size as f32 + r;
        let seen = |x: f32, y: f32, r: f32| reach(x, o.w, r) && reach(y, o.h, r);
        let mut assistant = false;
        let mut ok = true;
        d.0.retain_mut(|shape| match shape {
            Shape::Circle(c) => {
                ok &= numbers(c);
                c.size = c.size.clamp(0., MAX_SIZE);
                c.border = c.border.clamp(0., c.size / 2.);
                c.blur = c.blur.clamp(0., MAX_BLUR);
                c.spread = c.spread.clamp(-MAX_BLUR, MAX_BLUR);
                seen(c.x, c.y, c.size + 3. * c.blur + c.spread.max(0.))
            }
            Shape::Line(l) => {
                ok &= line_numbers(l);
                l.width = l.width.clamp(0., MAX_BLUR);
                let far = |p: (f32, f32)| !seen(p.0, p.1, MAX_SIZE);
                !far(l.from) && !far(l.to)
            }
            // Once is enough.
            Shape::Assistant => !std::mem::replace(&mut assistant, true),
        });
        if !ok {
            return Err(Failure::Answer("shapes"));
        }
        if !assistant {
            d.assistant();
        }
        Ok(d)
    }
}

fn numbers(c: &Circle) -> bool {
    [c.x, c.y, c.size, c.border, c.blur, c.spread]
        .into_iter()
        .chain(
            [c.fill, c.border_color, c.glow]
                .into_iter()
                .flat_map(|c| [c.h, c.s, c.l, c.a]),
        )
        .all(f32::is_finite)
}

fn line_numbers(l: &Line) -> bool {
    let c = l.color;
    [
        l.from.0, l.from.1, l.to.0, l.to.1, l.width, c.h, c.s, c.l, c.a,
    ]
    .into_iter()
    .all(f32::is_finite)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::interactions::view::start_data;
    use crate::monitors::Layout;
    use crate::monitors::testing::{layouts, owner};
    use action_plugin::{Settings, hsla};
    use pet_space::FlightRange;

    const OTTO: PetShape = PetShape {
        body: (30, 25, 163, 202),
        size: 0.7,
    };

    pub fn start_on(layout: &Layout, at: [i32; 2]) -> Start {
        start_with(layout, at, OTTO, FlightRange::All)
    }

    fn start_with(layout: &Layout, at: [i32; 2], shape: PetShape, range: FlightRange) -> Start {
        let rect = layout.pet_rect(&shape, at);
        let travel = layout.travel(range, shape.body_at(rect));
        let cursor = (at[0] + 60, at[1] + 60);
        start_data(
            &travel,
            shape,
            14658,
            rect,
            cursor,
            1.,
            1,
            12,
            Settings::default(),
        )
    }

    fn input(time: f64, button: bool) -> Input {
        Input {
            time,
            dt: 0.008,
            cursor: (0., 0.),
            button,
            keys: true,
        }
    }

    fn step(pos: (f32, f32)) -> Step {
        Step {
            pos,
            scale: 1.,
            action: "rest".into(),
            progress: 0.,
            in_hand: false,
            end: None,
        }
    }

    const ANY: fn(&str) -> bool = |_| true;

    fn guard() -> Guard {
        Guard::new(&start_on(&owner(), [900, 800]))
    }

    #[test]
    fn numbers_that_make_no_sense_are_a_failure() {
        let mut g = guard();
        g.take(&input(0.1, false), step((500., 900.)), ANY).unwrap();
        let before = g.now.clone();
        let good = || step((600., 900.));
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30] {
            let bad = [
                step((v, 0.)),
                step((0., v)),
                Step { scale: v, ..good() },
                Step {
                    end: Some(End::WalkTo(0., v)),
                    ..good()
                },
                Step {
                    progress: f64::from(v) * 1e300 * 1e300,
                    ..good()
                },
            ];
            for bad in bad {
                assert!(g.take(&input(0.2, false), bad, ANY).is_err(), "{v}");
                // The last good place is still there for the end.
                assert_eq!(g.now, before);
            }
        }
        // A scale that no monitor has, and an action that nobody has.
        for scale in [0., 1.5, -1.] {
            let bad = Step { scale, ..good() };
            let e = g.take(&input(0.2, false), bad, ANY);
            assert_eq!(e, Err(Failure::Answer("scale")));
        }
        let e = g.take(&input(0.2, false), good(), |a| a == "wave");
        assert_eq!(e, Err(Failure::Action("rest".into())));
    }

    #[test]
    fn far_away_becomes_the_nearest_allowed_place() {
        let mut g = guard();
        g.take(&input(0.1, false), step((-5000., 900.)), ANY)
            .unwrap();
        assert_eq!((g.body().l, g.now.pos.1), (0., 900.));
        assert!(g.travel.area.contains(g.body()));
        // Staying on its monitor counts too.
        let start = start_with(&owner(), [900, 400], OTTO, FlightRange::Monitor);
        let mut g = Guard::new(&start);
        g.take(&input(0.1, false), step((2500., 300.)), ANY)
            .unwrap();
        assert!((g.body().r - 1920.).abs() < 0.1, "{:?}", g.body());
    }

    #[test]
    fn it_may_leave_the_area_only_in_the_hand_that_started() {
        let below = (900., 1650.);
        let held = |pos| Step {
            in_hand: true,
            ..step(pos)
        };
        let mut g = guard();
        // Over the taskbar of the primary, as when aiming.
        g.take(&input(0.1, true), held(below), ANY).unwrap();
        assert_eq!(g.now.pos, below);
        assert!(g.now.in_hand && !g.travel.area.contains(g.body()));
        // Not a thousand pixels away.
        g.take(&input(0.2, true), held((900., 9000.)), ANY).unwrap();
        assert!(g.travel.area.contains(g.body()));
        // Not being held, it has to be inside.
        g.take(&input(0.3, true), step(below), ANY).unwrap();
        assert!(g.travel.area.contains(g.body()));
        // Released: never again, whatever the plugin says.
        g.take(&input(0.4, false), held(below), ANY).unwrap();
        assert!(!g.now.in_hand && g.travel.area.contains(g.body()));
        g.take(&input(0.5, true), held(below), ANY).unwrap();
        assert!(!g.now.in_hand && g.travel.area.contains(g.body()));
    }

    #[test]
    fn the_assistant_is_always_drawn_once() {
        let g = guard();
        let mut d = Drawing::default();
        d.line((0., 0.), (9., 9.), 1., hsla(0., 0., 0., 1.));
        let drawn = g.check_drawing(d.clone()).unwrap();
        assert_eq!(drawn.0.last(), Some(&Shape::Assistant));
        d.0.insert(0, Shape::Assistant);
        d.assistant();
        let drawn = g.check_drawing(d).unwrap();
        assert_eq!(drawn.0[0], Shape::Assistant);
        assert_eq!(drawn.0.len(), 2);
    }

    #[test]
    fn drawings_have_limits() {
        let g = guard();
        let circle = |change: fn(&mut Circle)| {
            let mut c = Circle {
                x: 100.,
                y: 100.,
                size: 10.,
                ..Circle::default()
            };
            change(&mut c);
            g.check_drawing(Drawing(vec![Shape::Circle(c)]))
        };
        assert!(circle(|c| c.x = f32::NAN).is_err());
        assert!(circle(|c| c.glow.a = f32::INFINITY).is_err());
        let huge = circle(|c| {
            c.size = 1e30;
            c.blur = 1e30;
        });
        let Shape::Circle(c) = huge.unwrap().0[0] else {
            panic!()
        };
        assert_eq!((c.size, c.blur), (MAX_SIZE, MAX_BLUR));
        // Nothing to see: not drawn.
        assert_eq!(circle(|c| c.x = 1e9).unwrap().0, [Shape::Assistant]);
        let many = Drawing(vec![Shape::Assistant; MAX_SHAPES + 1]);
        assert!(g.check_drawing(many).is_err());
    }

    #[test]
    fn an_interaction_that_does_nothing_ends_after_thirty_seconds() {
        let here = (900., 900.);
        let mut g = guard();
        g.take(&input(5., true), step(here), ANY).unwrap();
        // While a button is held it goes on.
        g.take(&input(60., true), step(here), ANY).unwrap();
        assert_eq!(g.now.end, None);
        // Trembling is not moving.
        for i in 0..29 {
            let x = here.0 + (i % 2) as f32;
            g.take(&input(61. + f64::from(i), false), step((x, here.1)), ANY)
                .unwrap();
            assert_eq!(g.now.end, None);
        }
        let mut moving = Guard::new(&start_on(&owner(), [900, 800]));
        g.take(&input(90.5, false), step(here), ANY).unwrap();
        assert_eq!(g.now.end, Some(End::Rest));
        for i in 0..1000 {
            let pos = (900. + (i % 100) as f32, 900.);
            moving
                .take(&input(f64::from(i), false), step(pos), ANY)
                .unwrap();
            assert_eq!(moving.now.end, None, "{i}");
        }
        // What the interaction says goes first.
        let end = Some(End::Cancelled);
        g.take(&input(91., false), Step { end, ..step(here) }, ANY)
            .unwrap();
        assert_eq!(g.now.end, end);
    }

    #[test]
    fn whatever_it_answers_the_body_stays_inside() {
        let mut rng = fastrand::Rng::with_seed(5);
        for layout in layouts() {
            for (range, size) in [
                (FlightRange::All, 0.3),
                (FlightRange::All, 2.),
                (FlightRange::Monitor, 0.7),
            ] {
                let shape = PetShape { size, ..OTTO };
                let mut g = Guard::new(&start_with(&layout, [700, 300], shape, range));
                for i in 0..600 {
                    let far = [50., 3000., 1e6][rng.usize(..3)];
                    let mut v = || (rng.f32() - 0.5) * far;
                    let answer = Step {
                        pos: (v() + 900., v() + 900.),
                        in_hand: i % 3 == 0,
                        ..step((0., 0.))
                    };
                    g.take(&input(f64::from(i), false), answer, ANY).unwrap();
                    let b = g.body();
                    assert!(g.travel.area.contains(b), "{i} {b:?} {layout:?}");
                }
            }
        }
    }

    #[test]
    fn one_that_fits_nowhere_keeps_its_centre_on_the_screen() {
        // A body of 266 x 354 px on a screen 300 px high.
        let mut layout = Layout(vec![crate::monitors::testing::mon(0, 0, 400, 348)]);
        layout.0[0].primary = true;
        let shape = PetShape { size: 2., ..OTTO };
        let mut g = Guard::new(&start_with(&layout, [0, 0], shape, FlightRange::All));
        for pos in [(-900., 50.), (3000., 3000.), (10., 10.)] {
            g.take(&input(1., false), step(pos), ANY).unwrap();
            let (x, y) = g.body().center();
            assert!((0. ..=400.).contains(&x) && (0. ..=300.).contains(&y));
        }
    }
}
