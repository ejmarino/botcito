//! The overlay of a running interaction: it reads the mouse and the keys, asks
//! the interaction where the assistant is and what to draw, and draws it.

use super::guard::Guard;
use super::{Failure, Grab, Play};
use crate::app::AppState;
use crate::monitors::{Layout, PetShape, Travel};
use crate::overlay::{self, Catcher, Outcome};
use crate::pet::Pet;
use crate::platform::{self, Handle, Rect};
use action_plugin::{Assistant, Circle, Color, End, Input, Line, Settings, Shape, Start};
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

/// Starts the interaction that `make` creates and opens its overlay. Nothing
/// opens if it fails.
pub fn open(
    launch: Launch,
    id: String,
    grab: Grab,
    settings: Settings,
    make: impl FnOnce(&Start) -> Result<Box<dyn Play>, Failure>,
    cx: &mut App,
) -> Result<(), Failure> {
    let state = cx.global::<AppState>();
    let shape = state.pet_shape();
    let body = shape.body_at(launch.pet_rect);
    let travel = state.layout.travel(state.config.slingshot_range, body);
    let start = start_data(
        &travel,
        shape,
        launch.pet.area,
        launch.pet_rect,
        launch.cursor,
        scale_near(&state.layout, body.center()),
        fastrand::u32(..),
        state.prefs().drag_max_fps,
        settings,
    );
    let play = make(&start)?;
    overlay::open(travel.overlay, cx, move |window, cx| {
        InteractionView::new(launch, id, grab, start, play, window, cx)
    });
    Ok(())
}

/// Scale of the monitor under the point, or of the closest one.
fn scale_near(layout: &Layout, p: (f32, f32)) -> f32 {
    layout.monitor_at(p).map_or(1., |m| m.scale)
}

pub struct InteractionView {
    id: String,
    play: Box<dyn Play>,
    /// What the interaction answers goes through here.
    guard: Guard,
    pet: Rc<Pet>,
    pet_handle: Handle,
    pet_hidden: bool,
    grab: Grab,
    catcher: Catcher,
    /// Screen rectangle of the overlay.
    area: Rect,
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
        id: String,
        grab: Grab,
        start: Start,
        play: Box<dyn Play>,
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
        Self {
            id,
            play,
            guard: Guard::new(&start),
            pet: launch.pet,
            pet_handle: launch.pet_handle,
            pet_hidden: false,
            grab,
            catcher: Catcher::new(window),
            area: start.travel.overlay,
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
            _ticker: ticker,
        }
    }

    /// The mouse in overlay px, its button and the keys of the interactions.
    fn mouse(&self, cx: &App) -> ((f32, f32), bool, bool) {
        #[cfg(debug_assertions)]
        if let Some(fake) = self.fake_mouse {
            let t = self.started.elapsed();
            return match fake {
                FakeMouse::Pull((x, y)) => {
                    let sf = self.guard.now.scale;
                    let at = (self.anchor.0 + x * sf, self.anchor.1 + y * sf);
                    (at, t <= fake_hold(), true)
                }
                FakeMouse::Near((x, y)) if t < Duration::from_secs(3) => {
                    let c = self.guard.body().center();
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
            held.holds(cx.global::<AppState>().config.interaction_keys),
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
        if !self.guard.now.in_hand {
            let b = self.guard.body();
            let enabled = now.duration_since(self.started) >= self.grab.after;
            let pad = self.grab.margin * self.guard.now.scale;
            let body = (b.l, b.t, b.r, b.b);
            if let Some(cursor) = self.catcher.check_if(enabled, self.area, body, pad) {
                let (x, y) = self.screen_pos(self.guard.now.pos);
                self.finish(Outcome::Caught { x, y, cursor }, window, cx);
                return false;
            }
        }

        let (cursor, button, keys) = self.mouse(cx);
        let input = Input {
            time: now.duration_since(self.started).as_secs_f64(),
            dt,
            cursor,
            button,
            keys,
        };
        let known = |action: &str| self.pet.recipes.named(action).is_some();
        let answer = self.play.tick(&input);
        if let Err(e) = answer.and_then(|step| self.guard.take(&input, step, known)) {
            self.fail(e, window, cx);
            return false;
        }
        let step = &self.guard.now;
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
        if let Some(outcome) = outcome {
            self.finish(outcome, window, cx);
            return false;
        }
        cx.notify();
        true
    }

    /// The interaction failed: the assistant rests at its last good place.
    fn fail(&mut self, why: Failure, window: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = self.screen_pos(self.guard.now.pos);
        self.finish(Outcome::Settled { x, y }, window, cx);
        let id = self.id.clone();
        cx.defer(move |cx| super::failed(&id, why, cx));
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
    let Some((r, follows_speed)) = pet.recipes.named(action) else {
        return (0, 0);
    };
    let progress = progress.clamp(0., 1e9);
    let col = if follows_speed {
        r.cycle(progress as usize)
    } else {
        r.frame(Duration::from_secs_f64(progress), None).0
    };
    (r.row, col)
}

impl Render for InteractionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        #[cfg(debug_assertions)]
        self.frames.push((now, self.guard.now.in_hand));
        let sf = window.scale_factor();
        let time = now.duration_since(self.started).as_secs_f64();
        let drawing = self.play.draw(time, sf);
        let shapes = match drawing.and_then(|d| self.guard.check_drawing(d)) {
            Ok(d) if !self.finished => d.0,
            // One last picture, with the assistant alone.
            Ok(_) => vec![Shape::Assistant],
            Err(e) => {
                if !self.finished {
                    self.finished = true;
                    cx.defer_in(window, |this, window, cx| this.fail(e, window, cx));
                }
                vec![Shape::Assistant]
            }
        };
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
                    let (now, win) = (&self.guard.now, self.guard.win);
                    let (r, c) = frame_of(&self.pet, &now.action, now.progress);
                    root.child(
                        img(self.pet.frame(r, c).image.clone())
                            .absolute()
                            .left(px(now.pos.0 / sf))
                            .top(px(now.pos.1 / sf))
                            .w(px(win.0 / sf))
                            .h(px(win.1 / sf)),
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
