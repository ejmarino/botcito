//! Proof that the bundled interactions play as they did inside the program: a
//! set of scripted runs (start, settings, seed and mouse), recorded once into
//! `action-plugins/recordings` and compared bit by bit ever since. See design
//! D13 of `openspec/changes/interaction-plugins`.
//!
//! `BOTCITO_RECORD=1 cargo test recordings` writes the files again. Only do it
//! when a mode is meant to change.

use super::guard::Guard;
use super::view::start_data;
use super::{Code, Failure, Play};
use crate::monitors::testing::{mon, owner};
use crate::monitors::{Layout, PetShape};
use action_plugin::{Circle, Drawing, End, Input, Interaction, Rng, Settings, Shape, Start, Step};
use pet_space::FlightRange;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;

const OTTO: PetShape = PetShape {
    body: (30, 25, 163, 202),
    size: 0.7,
};
const AREA: u32 = 14658;

/// A mouse: its place in screen px, the button and the keys, at a moment and
/// with the centre of the body (screen px) after the last step.
type Mouse = Box<dyn FnMut(f64, (f32, f32)) -> ((f32, f32), bool, bool)>;

struct Script {
    name: String,
    layout: Layout,
    shape: PetShape,
    /// Corner of the pet window on the screen, and the press inside it.
    at: [i32; 2],
    press: (i32, i32),
    range: FlightRange,
    seed: u32,
    max_fps: u32,
    settings: Value,
    /// Until the end, or this many seconds.
    secs: f64,
    mouse: Mouse,
}

/// The owner's monitors, with the portrait one at 150%.
fn two_scales() -> Layout {
    let mut l = owner();
    l.0[1].scale = 1.5;
    l
}

fn one() -> Layout {
    Layout(vec![mon(0, 0, 1920, 1080)])
}

/// Pulls in a straight line to `(dx, dy)` from the press, in `hold` seconds.
fn pull(press: (i32, i32), (dx, dy): (f32, f32), hold: f64) -> Mouse {
    Box::new(move |t, _| {
        let k = (t / hold).min(1.) as f32;
        let at = (press.0 as f32 + dx * k, press.1 as f32 + dy * k);
        (at, t < hold, true)
    })
}

/// Runs towards the assistant at `speed` px/s until `stop` px away, and stays
/// still from `until` on.
fn chase(mut at: (f32, f32), speed: f32, stop: f32, until: f64) -> Mouse {
    let mut last = 0.;
    Box::new(move |t, c| {
        let dt = (t - last) as f32;
        last = t;
        let d = (c.0 - at.0, c.1 - at.1);
        let far = (d.0 * d.0 + d.1 * d.1).sqrt();
        if t < until && far > stop {
            let k = (speed * dt).min(far - stop) / far;
            at = (at.0 + d.0 * k, at.1 + d.1 * k);
        }
        (at, false, true)
    })
}

/// The mouse of `BOTCITO_CATCH`: next to the assistant, and then away.
fn near(offset: (f32, f32), until: f64) -> Mouse {
    Box::new(move |t, c| {
        let at = if t < until {
            (c.0 + offset.0, c.1 + offset.1)
        } else {
            (-1e6, -1e6)
        };
        (at, false, true)
    })
}

fn slingshot_scripts() -> Vec<Script> {
    let throw = |name: &str, at: [i32; 2], by: (f32, f32), range, home: bool| Script {
        name: name.into(),
        layout: owner(),
        shape: OTTO,
        at,
        press: (at[0] + 70, at[1] + 80),
        range,
        seed: 11,
        max_fps: 12,
        settings: json!({ "return_home": home, "trajectory": true }),
        secs: 25.,
        mouse: pull((at[0] + 70, at[1] + 80), by, 0.5),
    };
    use FlightRange::{All, Monitor};
    let floor = [900, 880];
    let mut out = vec![
        throw("short-pull", floor, (6., -5.), All, true),
        throw("to-the-right", floor, (-180., 120.), All, true),
        throw("to-the-left", floor, (170., 90.), All, false),
        throw("straight-up", floor, (0., 130.), All, true),
        throw("at-the-floor", [900, 300], (40., -400.), All, true),
        throw("along-the-floor", floor, (-900., 10.), Monitor, true),
        throw("one-monitor", floor, (-200., 60.), Monitor, false),
        throw("from-the-portrait", [2400, 1000], (200., 150.), All, true),
        throw("from-its-top", [2400, -640], (150., 60.), All, true),
    ];
    let mut s = throw("two-scales", [1500, 600], (-150., 60.), All, true);
    s.layout = two_scales();
    out.push(s);
    let mut s = throw("two-scales-back", [2100, 500], (260., 20.), All, true);
    s.layout = two_scales();
    out.push(s);
    let mut s = throw("big-and-heavy", [500, 600], (-160., 150.), All, true);
    s.shape.size = 1.8;
    s.max_fps = 0;
    s.layout = one();
    out.push(s);
    let mut s = throw("small-no-preview", floor, (-120., 130.), All, true);
    s.shape.size = 0.3;
    s.seed = 99;
    s.settings = json!({ "return_home": true, "trajectory": false });
    out.push(s);
    // The keys go first: cancelled 60 ms later.
    let mut s = throw("keys-released", floor, (-150., 100.), All, true);
    let mut hand = pull(s.press, (-150., 100.), 9.);
    s.mouse = Box::new(move |t, c| {
        let (at, button, _) = hand(t, c);
        (at, button, t < 0.7)
    });
    out.push(s);
    // The keys a hair before the button: it still flies.
    let mut s = throw("keys-just-before", floor, (-150., 100.), All, true);
    let mut hand = pull(s.press, (-150., 100.), 0.6);
    s.mouse = Box::new(move |t, c| {
        let (at, button, _) = hand(t, c);
        (at, button, t < 0.57)
    });
    out.push(s);
    // Held still for a while, over the taskbar.
    let mut s = throw("held-over-the-taskbar", floor, (-30., 110.), All, false);
    s.mouse = pull(s.press, (-30., 110.), 1.5);
    out.push(s);
    out
}

fn catch_me_scripts() -> Vec<Script> {
    use FlightRange::{All, Monitor};
    let mut out = Vec::new();
    for propulsion in ["gas", "fire", "bubbles"] {
        let mut add = |name: &str, at: [i32; 2], range, secs: f64, mouse: Mouse| {
            out.push(Script {
                name: format!("{propulsion}-{name}"),
                layout: owner(),
                shape: OTTO,
                at,
                press: (at[0] + 70, at[1] + 80),
                range,
                seed: 5,
                max_fps: 12,
                settings: json!({ "speed": 100, "propulsion": propulsion }),
                secs,
                mouse,
            })
        };
        add("near", [900, 880], All, 12., near((-150., 40.), 3.));
        add(
            "alone",
            [900, 300],
            All,
            12.,
            Box::new(|_, _| ((960., 380.), false, true)),
        );
        add(
            "chase",
            [1500, 450],
            All,
            9.,
            chase((1300., 530.), 900., 60., 5.),
        );
        add(
            "chase-one-monitor",
            [1500, 450],
            Monitor,
            9.,
            chase((1300., 530.), 900., 60., 5.),
        );
        add(
            "corner",
            [0, 0],
            All,
            9.,
            chase((300., 300.), 1500., 120., 4.),
        );
        add(
            "top-of-the-portrait",
            [2400, -640],
            All,
            9.,
            chase((2450., -500.), 500., 90., 4.),
        );
        add(
            "under-the-mouse",
            [300, 880],
            Monitor,
            8.,
            chase((370., 960.), 4000., 0., 3.),
        );
    }
    let changes: [fn(&mut Script); 3] = [
        |s| {
            s.name += "-two-scales";
            s.layout = two_scales();
        },
        |s| {
            s.name += "-fast";
            s.settings["speed"] = json!(300);
            s.max_fps = 0;
        },
        |s| {
            s.name += "-slow";
            s.settings["speed"] = json!(25);
            s.seed = 77;
        },
    ];
    for (i, propulsion) in ["gas", "fire", "bubbles"].into_iter().enumerate() {
        for (j, change) in changes.iter().enumerate() {
            let mut s = Script {
                name: format!("{propulsion}-chase"),
                layout: owner(),
                shape: OTTO,
                at: [1600, 500],
                press: (1670, 580),
                range: All,
                seed: 21 + i as u32,
                max_fps: 12,
                settings: json!({ "speed": 100, "propulsion": propulsion }),
                secs: 9.,
                mouse: chase((1400., 560.), 700. + 300. * j as f32, 80., 5.),
            };
            change(&mut s);
            out.push(s);
        }
    }
    out
}

/// Everything an interaction answers, in one number (FNV-1a).
struct Hash(u64);

impl Hash {
    fn add(&mut self, bits: u64) {
        for b in bits.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn floats(&mut self, list: &[f32]) {
        for v in list {
            self.add(v.to_bits().into());
        }
    }

    fn step(&mut self, s: &Step) {
        self.floats(&[s.pos.0, s.pos.1, s.scale]);
        for b in s.action.bytes() {
            self.add(b.into());
        }
        self.add(s.progress.to_bits());
        self.add(s.in_hand.into());
    }

    fn drawing(&mut self, d: &Drawing) {
        self.add(d.0.len() as u64);
        for shape in &d.0 {
            match shape {
                Shape::Circle(c) => {
                    let Circle {
                        x,
                        y,
                        size,
                        fill,
                        border,
                        border_color,
                        glow,
                        blur,
                        spread,
                    } = *c;
                    self.add(1);
                    self.floats(&[x, y, size, border, blur, spread]);
                    for c in [fill, border_color, glow] {
                        self.floats(&[c.h, c.s, c.l, c.a]);
                    }
                }
                Shape::Line(l) => {
                    self.add(2);
                    self.floats(&[l.from.0, l.from.1, l.to.0, l.to.1, l.width]);
                    self.floats(&[l.color.h, l.color.s, l.color.l, l.color.a]);
                }
                Shape::Assistant => self.add(3),
            }
        }
    }
}

/// Plays a script. Calls `see` with the input, the step and the drawing.
fn run(
    script: &mut Script,
    make: &dyn Fn(Start) -> Box<dyn Play>,
    mut see: impl FnMut(&Input, &Step, Option<&Drawing>),
) {
    let rect = script.layout.pet_rect(&script.shape, script.at);
    let travel = script
        .layout
        .travel(script.range, script.shape.body_at(rect));
    let settings = script.settings.as_object().unwrap().clone();
    let start = start_data(
        &travel,
        script.shape,
        AREA,
        rect,
        script.press,
        script.layout.0[0].scale,
        script.seed,
        script.max_fps,
        Settings(settings),
    );
    let o = travel.overlay;
    let mut center = start.craft().center();
    let mut play = make(start);
    // Steps like the real ones: about 8 ms, sometimes late, and once a long one.
    let mut rng = Rng::with_seed(1234);
    let mut time = 0f64;
    let mut n = 0;
    while time < script.secs {
        n += 1;
        let dt = match n {
            200 => 0.09,
            _ if n % 37 == 0 => 0.0166,
            _ => 0.008 + f64::from(rng.f32()) * 0.0015,
        };
        time += dt;
        let on_screen = (center.0 + o.x as f32, center.1 + o.y as f32);
        let (at, button, keys) = (script.mouse)(time, on_screen);
        let input = Input {
            time,
            dt: (dt as f32).min(0.05),
            cursor: (at.0 - o.x as f32, at.1 - o.y as f32),
            button,
            keys,
        };
        let step = play.tick(&input).unwrap();
        let (w, h) = script.shape.window(step.scale);
        let b = script.shape.body_in((w as f32, h as f32));
        center = (step.pos.0 + (b.0 + b.2) / 2., step.pos.1 + (b.1 + b.3) / 2.);
        // The screen is drawn every other step, a bit later.
        let drawn =
            (n % 2 == 0).then(|| play.draw(time + 0.003, script.layout.0[0].scale).unwrap());
        see(&input, &step, drawn.as_ref());
        if step.end.is_some() {
            break;
        }
    }
}

/// The run as text: one line every 20 steps, with a number that depends on
/// every bit of every answer so far.
fn record(script: &mut Script, make: &dyn Fn(Start) -> Box<dyn Play>) -> String {
    let mut hash = Hash(0xcbf2_9ce4_8422_2325);
    let (mut n, mut shapes) = (0, 0);
    let mut out = format!("# {}\n", script.name);
    run(script, make, |_, step, drawing| {
        n += 1;
        hash.step(step);
        if let Some(d) = drawing {
            shapes = d.0.len();
            hash.drawing(d);
        }
        let end = step.end.map(|e| match e {
            End::WalkTo(x, y) => format!(" WalkTo({x:?}, {y:?})"),
            e => format!(" {e:?}"),
        });
        if n % 20 == 1 || end.is_some() {
            writeln!(
                out,
                "{n} {:?} {:?} x{:?} {} {:.2} shapes {shapes} {:016x}{}",
                step.pos.0,
                step.pos.1,
                step.scale,
                step.action,
                step.progress,
                hash.0,
                end.unwrap_or_default(),
            )
            .unwrap();
        }
    });
    out
}

fn file(id: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("action-plugins/recordings")
        .join(format!("{id}.txt"))
}

/// Compares the scripts of an interaction with their recording.
fn check(id: &str, scripts: Vec<Script>, make: &dyn Fn(Start) -> Box<dyn Play>) {
    let path = file(id);
    let new: String = scripts
        .into_iter()
        .map(|mut s| record(&mut s, make))
        .collect();
    if std::env::var_os("BOTCITO_RECORD").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &new).unwrap();
    }
    let old = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\r\n", "\n");
    let mut name = "";
    for (i, (a, b)) in old.lines().zip(new.lines()).enumerate() {
        if a.starts_with('#') {
            name = a;
        }
        assert_eq!(a, b, "{id} {name}, line {}", i + 1);
    }
    assert_eq!(old.lines().count(), new.lines().count(), "{id}");
}

/// An interaction inside this program.
struct Native<T>(T);

impl<T: Interaction> Play for Native<T> {
    fn tick(&mut self, input: &Input) -> Result<Step, Failure> {
        Ok(self.0.tick(input))
    }

    fn draw(&mut self, time: f64, scale: f32) -> Result<Drawing, Failure> {
        let mut out = Drawing::default();
        self.0.draw(time, scale, &mut out);
        Ok(out)
    }
}

fn slingshot(start: Start) -> Box<dyn Play> {
    Box::new(Native(slingshot::Slingshot::start(start)))
}

fn catch_me(start: Start) -> Box<dyn Play> {
    Box::new(Native(catch_me::CatchMe::start(start)))
}

/// The bundled plugins, built now as `scripts/build-plugins.ps1` does.
fn wasm(id: &str) -> Code {
    static TARGET: OnceLock<PathBuf> = OnceLock::new();
    let dir = TARGET.get_or_init(|| {
        let root = env!("CARGO_MANIFEST_DIR");
        // Somewhere inside the build folder, whatever it is.
        let dir = PathBuf::from(env!("OUT_DIR")).join("plugins");
        let cargo = PathBuf::from(env!("CARGO"));
        let done = std::process::Command::new(&cargo)
            .current_dir(root)
            // The compiler of this program, also without cargo around.
            .env("RUSTC", cargo.with_file_name("rustc"))
            .args(["build", "--quiet", "--locked", "--profile", "plugin"])
            .args(["--target", "wasm32-unknown-unknown"])
            .args(["-p", "slingshot", "-p", "catch-me"])
            .arg("--target-dir")
            .arg(&dir)
            .status()
            .unwrap();
        assert!(done.success(), "the plugins build");
        dir.join("wasm32-unknown-unknown/plugin")
    });
    let file = dir.join(format!("{}.wasm", id.replace('-', "_")));
    Code::check(&std::fs::read(file).unwrap()).unwrap()
}

#[test]
fn recordings_of_the_slingshot() {
    check("slingshot", slingshot_scripts(), &slingshot);
}

#[test]
fn recordings_of_catch_me() {
    check("catch-me", catch_me_scripts(), &catch_me);
}

#[test]
fn recordings_of_the_slingshot_as_a_plugin() {
    let code = wasm("slingshot");
    check("slingshot", slingshot_scripts(), &|s| {
        Box::new(code.start(&s).unwrap())
    });
}

#[test]
fn recordings_of_catch_me_as_a_plugin() {
    let code = wasm("catch-me");
    check("catch-me", catch_me_scripts(), &|s| {
        Box::new(code.start(&s).unwrap())
    });
}

/// The most work of a call, in all the scripts, is far from the limit.
#[test]
fn bundled_plugins_use_a_small_part_of_the_limit() {
    struct Meter(super::runtime::Running, Rc<Cell<[u64; 2]>>);
    impl Meter {
        fn note(&self, call: usize) {
            let mut most = self.1.get();
            most[call] = most[call].max(self.0.used());
            self.1.set(most);
        }
    }
    impl Play for Meter {
        fn tick(&mut self, input: &Input) -> Result<Step, Failure> {
            let out = self.0.tick(input);
            self.note(0);
            out
        }

        fn draw(&mut self, time: f64, scale: f32) -> Result<Drawing, Failure> {
            let out = self.0.draw(time, scale);
            self.note(1);
            out
        }
    }
    for (id, scripts) in [
        ("slingshot", slingshot_scripts()),
        ("catch-me", catch_me_scripts()),
    ] {
        let code = wasm(id);
        let most = Rc::new(Cell::new([0; 2]));
        for mut s in scripts {
            let make = |start: Start| -> Box<dyn Play> {
                Box::new(Meter(code.start(&start).unwrap(), most.clone()))
            };
            run(&mut s, &make, |_, _, _| {});
        }
        let part = most.get().map(|w| w as f64 / super::runtime::FUEL as f64);
        println!(
            "{id}: {:.1}% of the limit in a step, {:.1}% in a drawing",
            part[0] * 100.,
            part[1] * 100.
        );
        assert!(part.iter().all(|p| *p < 0.5), "{id} {part:?}");
    }
}

/// What Botcito checks never changes anything in the bundled interactions.
#[test]
fn the_guard_leaves_the_bundled_interactions_alone() {
    type Make = fn(Start) -> Box<dyn Play>;
    let known = |action: &str| {
        let mut all = crate::recipes::plugin_actions().into_iter();
        all.any(|a| a.name == action)
    };
    let modes: [(Vec<Script>, Make); 2] = [
        (slingshot_scripts(), slingshot),
        (catch_me_scripts(), catch_me),
    ];
    for (scripts, make) in modes {
        for mut s in scripts {
            let guard = RefCell::new(None);
            let make = |start: Start| {
                *guard.borrow_mut() = Some(Guard::new(&start));
                make(start)
            };
            let name = s.name.clone();
            run(&mut s, &make, |input, step, drawing| {
                let mut guard = guard.borrow_mut();
                let guard = guard.as_mut().unwrap();
                guard.take(input, step.clone(), known).unwrap();
                let in_hand = step.in_hand && input.button;
                let step = Step {
                    in_hand,
                    ..step.clone()
                };
                assert_eq!(guard.now, step, "{name}");
                if let Some(d) = drawing {
                    // Only what is out of the screen may be left out.
                    let checked = guard.check_drawing(d.clone()).unwrap();
                    assert!(checked.0.iter().all(|s| d.0.contains(s)), "{name}");
                }
            });
        }
    }
}

/// The portable functions move the assistant the same as those of Windows.
#[test]
fn portable_math_changes_nothing_that_can_be_seen() {
    let path = |scripts: Vec<Script>, make: &dyn Fn(Start) -> Box<dyn Play>, system: bool| {
        action_plugin::math::SYSTEM.set(system);
        let mut all: Vec<(String, Vec<(f32, f32)>)> = Vec::new();
        for mut s in scripts {
            let mut steps = Vec::new();
            run(&mut s, make, |_, step, _| steps.push(step.pos));
            all.push((s.name, steps));
        }
        action_plugin::math::SYSTEM.set(false);
        all
    };
    let mut worst = 0f32;
    type Mode = (fn() -> Vec<Script>, fn(Start) -> Box<dyn Play>);
    let modes: [Mode; 2] = [(slingshot_scripts, slingshot), (catch_me_scripts, catch_me)];
    for (scripts, make) in modes {
        let (own, windows) = (path(scripts(), &make, false), path(scripts(), &make, true));
        for ((name, a), (_, b)) in own.iter().zip(&windows) {
            // The mouse reaches its very centre: a hair decides where it goes.
            if name.ends_with("under-the-mouse") {
                continue;
            }
            assert_eq!(a.len(), b.len(), "{name}");
            for (a, b) in a.iter().zip(b) {
                let far = (a.0 - b.0).hypot(a.1 - b.1);
                assert!(far <= 0.1, "{name}: {far} px");
                worst = worst.max(far);
            }
        }
    }
    println!("at most {worst} px apart");
}
