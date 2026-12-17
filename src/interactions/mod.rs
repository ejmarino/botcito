//! Interactions: ways to play with the assistant that take it out of its window
//! for a while. Botcito owns the window, the mouse and the end; the interaction
//! says where the assistant goes and what to draw.

mod view;

#[cfg(test)]
mod recordings;

#[cfg(debug_assertions)]
pub use view::FakeMouse;
pub use view::{Launch, open};

use action_plugin::{Drawing, Input, Interaction, Step};
use std::time::Duration;

/// A running interaction.
pub trait Play {
    fn tick(&mut self, input: &Input) -> Step;
    fn draw(&mut self, time: f64, scale: f32) -> Drawing;
}

impl<T: Interaction> Play for T {
    fn tick(&mut self, input: &Input) -> Step {
        Interaction::tick(self, input)
    }

    fn draw(&mut self, time: f64, scale: f32) -> Drawing {
        let mut out = Drawing::default();
        Interaction::draw(self, time, scale, &mut out);
        out
    }
}

/// How the user can grab the assistant while an interaction runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    /// Presses sooner than this after the start don't count.
    pub after: Duration,
    /// How far around the body a press counts, logical px.
    pub margin: f32,
}
