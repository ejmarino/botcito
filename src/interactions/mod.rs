//! Interactions: ways to play with the assistant that take it out of its window
//! for a while. Botcito owns the window, the mouse and the end; the interaction
//! says where the assistant goes and what to draw.

mod guard;
// Used from the next step on.
#[allow(dead_code)]
mod runtime;
mod view;

#[cfg(test)]
mod recordings;

pub use runtime::Failure;
#[cfg(debug_assertions)]
pub use view::FakeMouse;
pub use view::{Launch, open};

use action_plugin::{Drawing, Input, Interaction, Step};
use std::time::Duration;

/// A running interaction.
pub trait Play {
    fn tick(&mut self, input: &Input) -> Result<Step, Failure>;
    fn draw(&mut self, time: f64, scale: f32) -> Result<Drawing, Failure>;
}

/// An interaction inside this program.
pub struct Native<T>(pub T);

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

/// An interaction was stopped because it went wrong.
fn failed(id: &str, why: Failure, _: &mut gpui::App) {
    eprintln!("botcito: the interaction \"{id}\" failed: {why:?}");
}

/// How the user can grab the assistant while an interaction runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    /// Presses sooner than this after the start don't count.
    pub after: Duration,
    /// How far around the body a press counts, logical px.
    pub margin: f32,
}
