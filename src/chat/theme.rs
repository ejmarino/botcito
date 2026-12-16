//! Chat window palette (light and dark) and fonts. Colours follow the theme
//! made current by [`crate::appearance::apply`].

use crate::appearance::pick;
use gpui::{Hsla, rgb, rgba};

pub const FONT: &str = "Segoe UI Variable Text";
/// Optical size for headings (16-20px).
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";

fn c(light: u32, dark: u32) -> Hsla {
    rgb(pick(light, dark)).into()
}
fn ca(light: u32, dark: u32) -> Hsla {
    rgba(pick(light, dark)).into()
}

pub fn ground() -> Hsla {
    c(0xfaf9f5, 0x262624)
}
pub fn bubble() -> Hsla {
    c(0xf0eee6, 0x3a3935)
}
pub fn ink() -> Hsla {
    c(0x1f1e1d, 0xecebe6)
}
/// Secondary text; >= 4.5:1 on the ground in both themes.
pub fn muted() -> Hsla {
    c(0x6b675e, 0xa9a59b)
}
/// Placeholder text; >= 4.5:1 on the control surface in both themes.
pub fn placeholder() -> Hsla {
    c(0x77736a, 0x9c988f)
}
pub fn hairline() -> Hsla {
    c(0xe6e3da, 0x393834)
}
pub fn control_border() -> Hsla {
    c(0xd6d2c6, 0x4a4843)
}
/// Border of a hovered control and of the focused composer (neutral, not accent).
pub fn control_border_strong() -> Hsla {
    c(0xb3ad9f, 0x6e6b63)
}
pub fn scrollbar() -> Hsla {
    ca(0x1f1e1d33, 0xecebe640)
}
pub fn surface() -> Hsla {
    c(0xffffff, 0x30302d)
}
pub fn hover() -> Hsla {
    c(0xf3f1ea, 0x383733)
}
pub fn code_bg() -> Hsla {
    c(0xefece3, 0x1e1e1c)
}
/// The one action colour: Send, the caret, and the keyboard-focused control's ring.
pub fn accent() -> Hsla {
    c(0xc96442, 0xd97757)
}
pub fn accent_hover() -> Hsla {
    c(0xb5583a, 0xe48a6c)
}
/// Text and icons on the accent.
pub fn on_accent() -> Hsla {
    c(0xffffff, 0x1f1e1d)
}
pub fn selection() -> Hsla {
    ca(0xc964423d, 0xd9775752)
}
pub fn error() -> Hsla {
    c(0xb3261e, 0xf2847b)
}
pub fn shadow() -> Hsla {
    ca(0x2a22183a, 0x00000080)
}
pub fn composer_shadow() -> Hsla {
    ca(0x2a22180f, 0x00000033)
}
