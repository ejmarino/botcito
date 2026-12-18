//! What a plugin can draw.

/// Hue, saturation, lightness and opacity, each from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Color {
    pub h: f32,
    pub s: f32,
    pub l: f32,
    pub a: f32,
}

pub fn hsla(h: f32, s: f32, l: f32, a: f32) -> Color {
    Color { h, s, l, a }
}

/// A circle. What is not set is transparent.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Circle {
    /// Its centre.
    pub x: f32,
    pub y: f32,
    /// Diameter.
    pub size: f32,
    pub fill: Color,
    /// Width of the border, inside the circle.
    pub border: f32,
    pub border_color: Color,
    /// A soft halo behind it: how blurred, and how much bigger on each side.
    pub glow: Color,
    pub blur: f32,
    pub spread: f32,
}

impl Circle {
    /// A round, blurred puff of smoke or gas.
    pub fn puff(x: f32, y: f32, size: f32, fill: Color, glow: Color) -> Circle {
        Circle {
            x,
            y,
            size,
            fill,
            glow,
            blur: size * 0.9,
            spread: size * 0.15,
            ..Circle::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Line {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub width: f32,
    pub color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Circle(Circle),
    Line(Line),
    /// The assistant, at its place. Botcito draws it last if it is not here.
    Assistant,
}

/// Shapes, each one over the ones before. At most 2000.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawing(pub Vec<Shape>);

impl Drawing {
    pub fn circle(&mut self, circle: Circle) {
        self.0.push(Shape::Circle(circle));
    }

    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
        self.0.push(Shape::Line(Line {
            from,
            to,
            width,
            color,
        }));
    }

    pub fn assistant(&mut self) {
        self.0.push(Shape::Assistant);
    }
}
