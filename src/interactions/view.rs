//! The overlay of a running interaction: it reads the mouse and the keys, asks
//! the interaction where the assistant is and what to draw, and draws it.

use super::{Grab, Play};
use crate::app::AppState;
use crate::monitors::{Extent, PetShape, Travel};
use crate::overlay::{self, Catcher, Outcome};
use crate::pet::Pet;
use crate::platform::{self, Handle, Rect};
use action_plugin::{Assistant, Circle, Color, End, Input, Line, Settings, Shape, Start, Step};
use gpui::{
    App, BoxShadow, Context, Div, Hsla, IntoElement, ParentElement, PathBuilder, Render, Styled,
    Task, Window, canvas, div, hsla, img, point, px,
};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The press that starts an interaction.
pub struct Launch {
    pub pet: Rc<Pet>,
    pub pet_handle: Handle,
    /// Pet window rectangle at the moment of the press (screen, physical px).
    pub pet_rect: Rect,
    /// Cursor at the moment of the press (screen, physical px).
    pub cursor: (i32, i32),
    #[cfg(debug_assertions)]
    pub fake_mouse: Option<FakeMouse>,
}

/// Debug builds: a mouse for trying an interaction without touching the real one.
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Copy)]
pub enum FakeMouse {
    /// Pulls this much (logical px), and lets go.
    Pull((f32, f32)),
    /// Stays at this offset from the pet for 3 s, and then leaves.
    Near((f32, f32)),
}

/// What a running interaction is told about the press.
#[allow(clippy::too_many_arguments)]
pub fn start_data(
    travel: &Travel,
    shape: PetShape,
    area: u32,
    rect: Rect,
    cursor: (i32, i32),
    scale: f32,
    seed: u32,
    max_fps: u32,
    settings: Settings,
) -> Start {
    let o = travel.overlay;
    Start {
        assistant: Assistant {
            x: rect.x - o.x,
            y: rect.y - o.y,
            w: rect.w,
            h: rect.h,
            body: shape.body,
            size: shape.size,
            area,
        },
        travel: travel.clone(),
        scale,
        cursor: ((cursor.0 - o.x) as f32, (cursor.1 - o.y) as f32),
        seed,
        max_fps,
        settings,
    }
}

/// Opens the overlay with the interaction that `make` creates.
pub fn open(
    launch: Launch,
    grab: Grab,
    settings: Settings,
    make: impl FnOnce(Start) -> Box<dyn Play> + 'static,
    cx: &mut App,
) {
    let state = cx.global::<AppState>();
    let shape = state.pet_shape();
    let max_fps = state.prefs().drag_max_fps;
    let range = state.config.slingshot_range;
    let travel = state.layout.travel(range, shape.body_at(launch.pet_rect));
    overlay::open(travel.overlay, cx, move |window, cx| {
        let start = start_data(
            &travel,
            shape,
            launch.pet.area,
            launch.pet_rect,
            launch.cursor,
            window.scale_factor(),
            fastrand::u32(..),
            max_fps,
            settings,
        );
        InteractionView::new(launch, grab, start, make, window, cx)
    });
}

pub struct InteractionView {
    play: Box<dyn Play>,
    pet: Rc<Pet>,
    pet_handle: Handle,
    pet_hidden: bool,
    shape: PetShape,
    grab: Grab,
    catcher: Catcher,
    /// Screen rectangle of the overlay.
    area: Rect,
    /// Where the assistant is, and its size and body there.
    now: Step,
    win: (f32, f32),
    body: (f32, f32, f32, f32),
    /// Monitor change the overlay was opened after.
    layout_gen: u64,
    started: Instant,
    last_tick: Instant,
    finished: bool,
    #[cfg(debug_assertions)]
    fake_mouse: Option<FakeMouse>,
    #[cfg(debug_assertions)]
    anchor: (f32, f32),
    #[cfg(debug_assertions)]
    frames: Vec<(Instant, bool)>,
    _ticker: Task<()>,
}

impl InteractionView {
    fn new(
        launch: Launch,
        grab: Grab,
        start: Start,
        make: impl FnOnce(Start) -> Box<dyn Play>,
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
        let craft = start.craft();
        let shape = PetShape {
            body: start.assistant.body,
            size: start.assistant.size,
        };
        let now = Instant::now();
        Self {
            pet: launch.pet,
            pet_handle: launch.pet_handle,
            pet_hidden: false,
            shape,
            grab,
            catcher: Catcher::new(window),
            area: start.travel.overlay,
            now: Step {
                // Until the interaction says otherwise.
                in_hand: true,
                ..Step::at(&craft, "rest", 0.)
            },
            win: craft.win,
            body: craft.body,
            layout_gen: cx.global::<AppState>().layout_gen,
            started: now,
            last_tick: now,
            finished: false,
            #[cfg(debug_assertions)]
            fake_mouse: launch.fake_mouse,
            #[cfg(debug_assertions)]
            anchor: start.cursor,
            #[cfg(debug_assertions)]
            frames: Vec::new(),
            play: make(start),
            _ticker: ticker,
        }
    }

    /// The body where the assistant is now, overlay px.
    fn body_now(&self) -> Extent {
        let (l, t, r, b) = self.body;
        Extent::new(l, t, r, b).moved(self.now.pos.0, self.now.pos.1)
    }

    /// The mouse in overlay px, its button and the keys of the interactions.
    fn mouse(&self, cx: &App) -> ((f32, f32), bool, bool) {
        #[cfg(debug_assertions)]
        if let Some(fake) = self.fake_mouse {
            let t = self.started.elapsed();
            return match fake {
                FakeMouse::Pull((x, y)) => {
                    let sf = self.now.scale;
                    let at = (self.anchor.0 + x * sf, self.anchor.1 + y * sf);
                    (at, t <= fake_hold(), true)
                }
                FakeMouse::Near((x, y)) if t < Duration::from_secs(3) => {
                    let c = self.body_now().center();
                    ((c.0 + x, c.1 + y), false, true)
                }
                FakeMouse::Near(_) => ((-1e6, -1e6), false, true),
            };
        }
        let (x, y) = platform::cursor_pos();
        let held = platform::modifiers_down();
        (
            ((x - self.area.x) as f32, (y - self.area.y) as f32),
            platform::primary_button_down(),
            held.holds(cx.global::<AppState>().config.slingshot_keys),
        )
    }

    /// Corner of the assistant's window on the screen.
    fn screen_pos(&self, (x, y): (f32, f32)) -> (i32, i32) {
        (
            self.area.x + x.round() as i32,
            self.area.y + y.round() as i32,
        )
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

        // A new press on the assistant grabs it. The overlay only stops letting
        // clicks through while the cursor is over it, so that press is not
        // delivered to the window underneath.
        if !self.now.in_hand {
            let b = self.body_now();
            let enabled = now.duration_since(self.started) >= self.grab.after;
            let pad = self.grab.margin * self.now.scale;
            let body = (b.l, b.t, b.r, b.b);
            if let Some(cursor) = self.catcher.check_if(enabled, self.area, body, pad) {
                let (x, y) = self.screen_pos(self.now.pos);
                self.finish(Outcome::Caught { x, y, cursor }, window, cx);
                return false;
            }
        }

        let (cursor, button, keys) = self.mouse(cx);
        let step = self.play.tick(&Input {
            time: now.duration_since(self.started).as_secs_f64(),
            dt,
            cursor,
            button,
            keys,
        });
        if step.scale != self.now.scale {
            let (w, h) = self.shape.window(step.scale);
            self.win = (w as f32, h as f32);
            self.body = self.shape.body_in(self.win);
        }
        let (x, y) = self.screen_pos(step.pos);
        let outcome = step.end.map(|end| match end {
            End::Cancelled => Outcome::Cancelled,
            End::Rest => Outcome::Settled { x, y },
            End::GetUp => Outcome::Landed { x, y, home: None },
            End::WalkTo(hx, hy) => Outcome::Landed {
                x,
                y,
                home: Some(self.screen_pos((hx, hy))),
            },
        });
        self.now = step;
        if let Some(outcome) = outcome {
            self.finish(outcome, window, cx);
            return false;
        }
        cx.notify();
        true
    }

    fn finish(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        self.finished = true;
        #[cfg(debug_assertions)]
        if self.fake_mouse.is_some() {
            self.report_frames();
        }
        overlay::finish(outcome, window, cx);
    }

    /// Debug builds: frame rate of an interaction with a pretend mouse.
    #[cfg(debug_assertions)]
    fn report_frames(&self) {
        let rate = |name: &str, times: Vec<Instant>| {
            if let [first, .., last] = times[..] {
                let n = times.len();
                let fps = (n - 1) as f32 / last.duration_since(first).as_secs_f32();
                eprintln!("botcito: {name}: {n} frames, {fps:.1} fps");
            }
        };
        let part = |held: bool| {
            let of = self.frames.iter().filter(|f| f.1 == held);
            of.map(|f| f.0).collect::<Vec<_>>()
        };
        rate("in the hand", part(true));
        rate("loose", part(false));
        let all: Vec<Instant> = self.frames.iter().map(|f| f.0).collect();
        let mut ms: Vec<f32> = all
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
            "botcito: interaction over {}x{}: {} frames, {:.1} fps, ms mean {mean:.1} p50 {:.1} p95 {:.1} max {:.1}",
            self.area.w,
            self.area.h,
            ms.len(),
            1000. / mean,
            at(0.5),
            at(0.95),
            at(1.),
        );
    }
}

/// Debug builds: how long a pretend pull lasts (`BOTCITO_AIM_MS`).
#[cfg(debug_assertions)]
fn fake_hold() -> Duration {
    let ms = std::env::var("BOTCITO_AIM_MS").ok();
    Duration::from_millis(ms.and_then(|v| v.parse().ok()).unwrap_or(400))
}

/// The frame of an action `progress` into it.
fn frame_of(pet: &Pet, action: &str, progress: f64) -> (usize, usize) {
    let Some(action) = crate::recipes::Action::from_name(action) else {
        return (0, 0);
    };
    let r = pet.recipes.get(action);
    let col = if action.speed_driven() {
        r.cycle(progress as usize)
    } else {
        r.frame(Duration::from_secs_f64(progress.max(0.)), None).0
    };
    (r.row, col)
}

impl Render for InteractionView {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        #[cfg(debug_assertions)]
        self.frames.push((now, self.now.in_hand));
        let sf = window.scale_factor();
        let time = now.duration_since(self.started).as_secs_f64();
        let mut shapes = self.play.draw(time, sf).0;
        if !shapes.contains(&Shape::Assistant) {
            shapes.push(Shape::Assistant);
        }

        let mut root = div().size_full().relative();
        let mut lines: Vec<Line> = Vec::new();
        for shape in shapes {
            if let Shape::Line(line) = shape {
                lines.push(line);
                continue;
            }
            if !lines.is_empty() {
                root = root.child(paint_lines(std::mem::take(&mut lines), sf));
            }
            root = match shape {
                Shape::Circle(c) => root.child(circle(&c, sf)),
                _ => {
                    let (r, c) = frame_of(&self.pet, &self.now.action, self.now.progress);
                    root.child(
                        img(self.pet.frame(r, c).image.clone())
                            .absolute()
                            .left(px(self.now.pos.0 / sf))
                            .top(px(self.now.pos.1 / sf))
                            .w(px(self.win.0 / sf))
                            .h(px(self.win.1 / sf)),
                    )
                }
            };
        }
        if !lines.is_empty() {
            root = root.child(paint_lines(lines, sf));
        }
        root
    }
}

fn color(c: Color) -> Hsla {
    hsla(c.h, c.s, c.l, c.a)
}

fn circle(c: &Circle, sf: f32) -> Div {
    let mut out = div()
        .absolute()
        .left(px((c.x - c.size / 2.) / sf))
        .top(px((c.y - c.size / 2.) / sf))
        .size(px(c.size / sf))
        .rounded_full();
    if c.fill.a > 0. {
        out = out.bg(color(c.fill));
    }
    if c.border > 0. {
        out = out
            .border(px(c.border / sf))
            .border_color(color(c.border_color));
    }
    if c.glow.a > 0. {
        out = out.shadow(vec![
            BoxShadow::new(px(0.), px(0.), color(c.glow))
                .blur_radius(px(c.blur / sf))
                .spread_radius(px(c.spread / sf)),
        ]);
    }
    out
}

/// Stroked straight lines.
fn paint_lines(lines: Vec<Line>, sf: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let at = |(x, y): (f32, f32)| bounds.origin + point(px(x / sf), px(y / sf));
            for line in lines {
                let mut b = PathBuilder::stroke(px(line.width / sf));
                b.move_to(at(line.from));
                b.line_to(at(line.to));
                if let Ok(path) = b.build() {
                    window.paint_path(path, color(line.color));
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
