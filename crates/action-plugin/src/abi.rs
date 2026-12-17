//! How values travel between Botcito and a plugin: fixed places in the plugin's
//! memory, little endian. Both sides use this module. The tables are in
//! `docs/action-plugins.md`, for plugins written without this crate.

use crate::{Circle, Color, Drawing, End, Input, Line, Shape, Step};

/// Version of the interface.
pub const API: u32 = 1;
pub const INPUT_SIZE: usize = 24;
pub const STEP_SIZE: usize = 48;
/// What `botcito_draw` receives, and what it points to.
pub const VIEW_SIZE: usize = 16;
pub const LIST_SIZE: usize = 8;
/// A shape.
pub const RECORD_SIZE: usize = 80;
/// The longest name of an action, in bytes.
pub const MAX_ACTION: u32 = 64;

const BUTTON: u32 = 1;
const KEYS: u32 = 2;
const IN_HAND: u32 = 1;

/// Reads fixed places of a block. Its size is checked by the caller.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().expect("4 bytes"))
    }

    fn f32(&self, at: usize) -> f32 {
        f32::from_bits(self.u32(at))
    }

    fn f64(&self, at: usize) -> f64 {
        f64::from_le_bytes(self.0[at..at + 8].try_into().expect("8 bytes"))
    }
}

fn put<const N: usize>(out: &mut [u8], at: usize, bytes: [u8; N]) {
    out[at..at + N].copy_from_slice(&bytes);
}

pub fn write_input(i: &Input) -> [u8; INPUT_SIZE] {
    let mut out = [0; INPUT_SIZE];
    put(&mut out, 0, i.time.to_le_bytes());
    put(&mut out, 8, i.dt.to_le_bytes());
    put(&mut out, 12, i.cursor.0.to_le_bytes());
    put(&mut out, 16, i.cursor.1.to_le_bytes());
    let flags = if i.button { BUTTON } else { 0 } | if i.keys { KEYS } else { 0 };
    put(&mut out, 20, flags.to_le_bytes());
    out
}

pub fn read_input(bytes: &[u8; INPUT_SIZE]) -> Input {
    let r = Reader(bytes);
    let flags = r.u32(20);
    Input {
        time: r.f64(0),
        dt: r.f32(8),
        cursor: (r.f32(12), r.f32(16)),
        button: flags & BUTTON != 0,
        keys: flags & KEYS != 0,
    }
}

/// `action` is the address of the name, which is a text apart.
pub fn write_step(s: &Step, action: u32) -> [u8; STEP_SIZE] {
    let mut out = [0; STEP_SIZE];
    put(&mut out, 0, s.progress.to_le_bytes());
    put(&mut out, 8, s.pos.0.to_le_bytes());
    put(&mut out, 12, s.pos.1.to_le_bytes());
    put(&mut out, 16, s.scale.to_le_bytes());
    put(&mut out, 20, action.to_le_bytes());
    put(&mut out, 24, (s.action.len() as u32).to_le_bytes());
    let flags = if s.in_hand { IN_HAND } else { 0 };
    put(&mut out, 28, flags.to_le_bytes());
    let (end, to) = match s.end {
        None => (0u32, (0., 0.)),
        Some(End::Cancelled) => (1, (0., 0.)),
        Some(End::Rest) => (2, (0., 0.)),
        Some(End::GetUp) => (3, (0., 0.)),
        Some(End::WalkTo(x, y)) => (4, (x, y)),
    };
    put(&mut out, 32, end.to_le_bytes());
    put(&mut out, 36, to.0.to_le_bytes());
    put(&mut out, 40, to.1.to_le_bytes());
    out
}

/// The step without the name of its action, and where the name is: address and
/// length. `None` for an end that does not exist.
pub fn read_step(bytes: &[u8; STEP_SIZE]) -> Option<(Step, u32, u32)> {
    let r = Reader(bytes);
    let end = match r.u32(32) {
        0 => None,
        1 => Some(End::Cancelled),
        2 => Some(End::Rest),
        3 => Some(End::GetUp),
        4 => Some(End::WalkTo(r.f32(36), r.f32(40))),
        _ => return None,
    };
    let step = Step {
        pos: (r.f32(8), r.f32(12)),
        scale: r.f32(16),
        action: "".into(),
        progress: r.f64(0),
        in_hand: r.u32(28) & IN_HAND != 0,
        end,
    };
    Some((step, r.u32(20), r.u32(24)))
}

pub fn write_view(time: f64, scale: f32) -> [u8; VIEW_SIZE] {
    let mut out = [0; VIEW_SIZE];
    put(&mut out, 0, time.to_le_bytes());
    put(&mut out, 8, scale.to_le_bytes());
    out
}

pub fn read_view(bytes: &[u8; VIEW_SIZE]) -> (f64, f32) {
    let r = Reader(bytes);
    (r.f64(0), r.f32(8))
}

/// Address of the first record, and how many there are.
pub fn write_list(records: u32, count: u32) -> [u8; LIST_SIZE] {
    let mut out = [0; LIST_SIZE];
    put(&mut out, 0, records.to_le_bytes());
    put(&mut out, 4, count.to_le_bytes());
    out
}

pub fn read_list(bytes: &[u8; LIST_SIZE]) -> (u32, u32) {
    let r = Reader(bytes);
    (r.u32(0), r.u32(4))
}

pub fn write_shapes(drawing: &Drawing, out: &mut Vec<u8>) {
    out.clear();
    for shape in &drawing.0 {
        let mut words = [0f32; RECORD_SIZE / 4];
        let kind: u32 = match shape {
            Shape::Circle(c) => {
                words[1..4].copy_from_slice(&[c.x, c.y, c.size]);
                words[4..8].copy_from_slice(&color(c.fill));
                words[8] = c.border;
                words[9..13].copy_from_slice(&color(c.border_color));
                words[13..17].copy_from_slice(&color(c.glow));
                words[17..19].copy_from_slice(&[c.blur, c.spread]);
                1
            }
            Shape::Line(l) => {
                words[1..4].copy_from_slice(&[l.from.0, l.from.1, l.width]);
                words[4..8].copy_from_slice(&color(l.color));
                words[8..10].copy_from_slice(&[l.to.0, l.to.1]);
                2
            }
            Shape::Assistant => 3,
        };
        out.extend(kind.to_le_bytes());
        out.extend(words[1..].iter().flat_map(|w| w.to_le_bytes()));
    }
}

fn color(c: Color) -> [f32; 4] {
    [c.h, c.s, c.l, c.a]
}

/// `None` if some record is of a kind that does not exist.
pub fn read_shapes(bytes: &[u8]) -> Option<Drawing> {
    let (records, _) = bytes.as_chunks::<RECORD_SIZE>();
    let shapes = records.iter().map(|record| {
        let r = Reader(record);
        let f = |word: usize| r.f32(word * 4);
        let color = |word: usize| Color {
            h: f(word),
            s: f(word + 1),
            l: f(word + 2),
            a: f(word + 3),
        };
        Some(match r.u32(0) {
            1 => Shape::Circle(Circle {
                x: f(1),
                y: f(2),
                size: f(3),
                fill: color(4),
                border: f(8),
                border_color: color(9),
                glow: color(13),
                blur: f(17),
                spread: f(18),
            }),
            2 => Shape::Line(Line {
                from: (f(1), f(2)),
                width: f(3),
                color: color(4),
                to: (f(8), f(9)),
            }),
            3 => Shape::Assistant,
            _ => return None,
        })
    });
    shapes.collect::<Option<Vec<_>>>().map(Drawing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hsla;

    #[test]
    fn inputs_and_views_come_back_the_same() {
        for (button, keys) in [(true, false), (false, true), (true, true), (false, false)] {
            let input = Input {
                time: 1_234.000_123,
                dt: 0.0083,
                cursor: (-12.5, 1e6),
                button,
                keys,
            };
            assert_eq!(read_input(&write_input(&input)), input);
        }
        assert_eq!(read_view(&write_view(0.1, 1.25)), (0.1, 1.25));
        assert_eq!(read_list(&write_list(64, 2000)), (64, 2000));
    }

    #[test]
    fn steps_come_back_the_same() {
        for end in [
            None,
            Some(End::Cancelled),
            Some(End::Rest),
            Some(End::GetUp),
            Some(End::WalkTo(-3.25, 900.)),
        ] {
            let step = Step {
                pos: (1.5, -2.5),
                scale: 1.25,
                action: "wave".into(),
                progress: 0.1 + 0.2,
                in_hand: end.is_none(),
                end,
            };
            let (back, at, len) = read_step(&write_step(&step, 77)).unwrap();
            assert_eq!((at, len), (77, 4));
            let action = "wave".into();
            assert_eq!(Step { action, ..back }, step);
        }
        let mut bad = [0; STEP_SIZE];
        bad[32] = 5;
        assert_eq!(read_step(&bad), None);
    }

    #[test]
    fn shapes_come_back_the_same() {
        let mut d = Drawing::default();
        d.circle(Circle {
            x: 1.,
            y: 2.,
            size: 3.,
            fill: hsla(0.1, 0.2, 0.3, 0.4),
            border: 5.,
            border_color: hsla(0.5, 0.6, 0.7, 0.8),
            glow: hsla(0.9, 0.11, 0.12, 0.13),
            blur: 14.,
            spread: 15.,
        });
        d.assistant();
        d.line((1., 2.), (3., 4.), 5., hsla(0.6, 0.7, 0.8, 0.9));
        let mut bytes = vec![9];
        write_shapes(&d, &mut bytes);
        assert_eq!(bytes.len(), 3 * RECORD_SIZE);
        assert_eq!(read_shapes(&bytes), Some(d));
        bytes[0] = 9;
        assert_eq!(read_shapes(&bytes), None);
        assert_eq!(read_shapes(&[]), Some(Drawing::default()));
    }
}
