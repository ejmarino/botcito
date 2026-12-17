//! Helper crate for Botcito's interaction plugins. An interaction is a type
//! that implements [`Interaction`]; see `docs/action-plugins.md` for a guide.
//!
//! Every position and size is in pixels of the screen, from the top left corner
//! of the overlay. Sizes that should look the same on every monitor have to be
//! multiplied by a scale: the one of the assistant's monitor for what moves,
//! the one of the overlay for what is only drawn.

pub mod abi;
pub mod exports;
pub mod math;
mod shapes;

pub use fastrand::Rng;
pub use pet_space;
pub use shapes::{Circle, Color, Drawing, Line, Shape, hsla};

use pet_space::Rect;
use pet_space::flight::Craft;
use pet_space::monitors::{PetShape, Travel};
use serde::{Deserialize, Serialize};

/// What a plugin does. Botcito calls `start` on the press, `tick` about every
/// 8 ms, and `draw` for each picture on the screen.
pub trait Interaction {
    fn start(start: Start) -> Self
    where
        Self: Sized;

    /// Moves on to `input.time`, and says where the assistant is.
    fn tick(&mut self, input: &Input) -> Step;

    /// What to draw at `time` (seconds since the start). `scale` is the one of
    /// the overlay.
    fn draw(&self, time: f64, scale: f32, out: &mut Drawing);
}

/// The assistant at the press.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assistant {
    /// Its window, of 192 x 208 cell pixels times its size and the scale.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// The solid body inside the cell: left, top, right, bottom, in cell pixels.
    pub body: (u32, u32, u32, u32),
    /// The size chosen in Options; 1 is 100%.
    pub size: f32,
    /// Solid pixels of its first frame, for an idea of its weight.
    pub area: u32,
}

/// Everything known when the interaction starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub assistant: Assistant,
    /// Monitors, and where the assistant may be.
    pub travel: Travel,
    /// Scale of the overlay, for an assistant that is on no monitor.
    pub scale: f32,
    /// The mouse at the press.
    pub cursor: (f32, f32),
    /// For [`rng`](Self::rng): another one each time.
    pub seed: u32,
    /// Most frames per second for animations that follow the speed; 0: no limit.
    pub max_fps: u32,
    /// The plugin's settings, as the user has them.
    pub settings: Settings,
}

impl Start {
    /// The assistant, ready to move and bounce.
    pub fn craft(&self) -> Craft {
        let (a, o) = (&self.assistant, self.travel.overlay);
        let rect = Rect {
            x: a.x + o.x,
            y: a.y + o.y,
            w: a.w,
            h: a.h,
        };
        let shape = PetShape {
            body: a.body,
            size: a.size,
        };
        Craft::new(self.travel.clone(), shape, rect, self.scale)
    }

    pub fn rng(&self) -> Rng {
        Rng::with_seed(self.seed.into())
    }
}

/// The values of the settings that `plugin.json` declares. Botcito always sends
/// all of them, so the fallbacks only show up for a wrong name or type.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings(pub serde_json::Map<String, serde_json::Value>);

impl Settings {
    pub fn toggle(&self, key: &str) -> bool {
        self.0.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    pub fn number(&self, key: &str) -> f32 {
        self.0.get(key).and_then(|v| v.as_f64()).unwrap_or(0.) as f32
    }

    pub fn choice(&self, key: &str) -> &str {
        self.0.get(key).and_then(|v| v.as_str()).unwrap_or("")
    }
}

/// What happened since the last step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Input {
    /// Seconds since the start.
    pub time: f64,
    /// Seconds since the last step, at most 0.05.
    pub dt: f32,
    pub cursor: (f32, f32),
    /// The left button is held.
    pub button: bool,
    /// The keys of the interactions are held.
    pub keys: bool,
}

/// How an interaction ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    /// As if nothing had happened: back to where it was.
    Cancelled,
    /// It rests where it is.
    Rest,
    /// It gets up where it is, with a jump.
    GetUp,
    /// It gets up and walks until the corner of its window is here.
    WalkTo(f32, f32),
}

/// Where the assistant is after a step, and what it does.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Corner of its window.
    pub pos: (f32, f32),
    /// Scale of the monitor it is on, which gives its size.
    pub scale: f32,
    /// Animation action: one of the plugin's or one of Botcito's.
    pub action: std::borrow::Cow<'static, str>,
    /// How far the action is: in seconds, or in frames if it follows the speed.
    pub progress: f64,
    /// The user is still holding it, and may take it out of the allowed area.
    /// It only counts until the button of the press is released.
    pub in_hand: bool,
    pub end: Option<End>,
}

impl Step {
    /// The assistant is where `craft` is.
    pub fn at(craft: &Craft, action: &'static str, progress: f64) -> Step {
        Step {
            pos: craft.pos,
            scale: craft.sf,
            action: action.into(),
            progress,
            in_hand: false,
            end: None,
        }
    }
}
