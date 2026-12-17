//! Where the assistant can be and how it moves there: the monitors, their
//! edges, the allowed area and the bounces. Shared by Botcito and by the
//! interaction plugins, so it has no window, no clock and no Windows calls.

pub mod flight;
pub mod monitors;

use serde::{Deserialize, Serialize};

/// Native size of a codex-pet cell.
pub const CELL_W: u32 = 192;
pub const CELL_H: u32 = 208;

/// Screen rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Which monitors a flying pet may cross.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FlightRange {
    /// Every monitor, wherever they touch.
    #[default]
    All,
    /// Only the one it starts on.
    Monitor,
}
