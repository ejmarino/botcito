//! Chat window palette and metrics.

use gpui::{Hsla, rgb, rgba};

pub const FONT: &str = "Segoe UI Variable Text";
/// Optical size for headings (16-20px).
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";

pub fn ground() -> Hsla {
    rgb(0xfaf9f5).into()
}
pub fn bubble() -> Hsla {
    rgb(0xf0eee6).into()
}
pub fn ink() -> Hsla {
    rgb(0x1f1e1d).into()
}
/// Secondary text; 5.1:1 on the ground.
pub fn muted() -> Hsla {
    rgb(0x6b675e).into()
}
/// Placeholder text; 4.6:1 on white.
pub fn placeholder() -> Hsla {
    rgb(0x77736a).into()
}
pub fn hairline() -> Hsla {
    rgb(0xe6e3da).into()
}
pub fn control_border() -> Hsla {
    rgb(0xd6d2c6).into()
}
/// Border of a hovered control and of the focused composer (neutral, not accent).
pub fn control_border_strong() -> Hsla {
    rgb(0xb3ad9f).into()
}
pub fn scrollbar() -> Hsla {
    rgba(0x1f1e1d33).into()
}
pub fn surface() -> Hsla {
    rgb(0xffffff).into()
}
pub fn hover() -> Hsla {
    rgb(0xf3f1ea).into()
}
pub fn code_bg() -> Hsla {
    rgb(0xefece3).into()
}
/// The one action colour: Send, the caret, and the keyboard-focused control's ring.
pub fn accent() -> Hsla {
    rgb(0xc96442).into()
}
pub fn accent_hover() -> Hsla {
    rgb(0xb5583a).into()
}
pub fn selection() -> Hsla {
    rgba(0xc964423d).into()
}
pub fn error() -> Hsla {
    rgb(0xb3261e).into()
}
pub fn shadow() -> Hsla {
    rgba(0x2a22183a).into()
}
