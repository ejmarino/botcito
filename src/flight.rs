//! A pet loose in an overlay: moving, bouncing off whatever is solid and
//! taking the size of the monitor it is on. Shared by the slingshot and
//! "Catch me if you can"; each adds its own forces.
//!
//! Positions are physical pixels relative to the overlay's corner.

use crate::monitors::{Area, Axis, Extent, PetShape, Travel};
use crate::platform::Rect;

const WALL_BOUNCE: f32 = 0.6;
const FLOOR_BOUNCE: f32 = 0.42;

/// A hit against something solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Physical px/s.
    pub speed: f32,
    pub at: (f32, f32),
    /// Surface normal, pointing back at the pet.
    pub n: (f32, f32),
}

/// The pet's solid body and its speed (physical px/s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flyer {
    pub body: Extent,
    pub vel: (f32, f32),
}

impl Flyer {
    /// Moves for `dt` seconds at display scale `sf`, bouncing. Returns the
    /// hits: a side first, then a floor or ceiling.
    pub fn advance(&mut self, area: &Area, sf: f32, dt: f32) -> [Option<Hit>; 2] {
        let mut hits = [None, None];
        let (dx, side) = area.slide(self.body, Axis::X, self.vel.0 * dt);
        self.body = self.body.moved(dx, 0.);
        if let Some(c) = side {
            hits[0] = Some(Hit {
                speed: self.vel.0.abs(),
                at: c.at,
                n: (-self.vel.0.signum(), 0.),
            });
            self.vel.0 *= -WALL_BOUNCE;
        }
        let (dy, end) = area.slide(self.body, Axis::Y, self.vel.1 * dt);
        self.body = self.body.moved(0., dy);
        if let Some(c) = end {
            hits[1] = Some(Hit {
                speed: self.vel.1.abs(),
                at: c.at,
                n: (0., -self.vel.1.signum()),
            });
            if self.vel.1 < 0. {
                self.vel.1 *= -WALL_BOUNCE;
            } else {
                self.vel.1 *= -FLOOR_BOUNCE;
                if self.vel.1.abs() < 140. * sf {
                    self.vel.1 = 0.;
                }
            }
        }
        hits
    }
}

/// The pet window as drawn in the overlay.
#[derive(Debug, Clone)]
pub struct Craft {
    pub travel: Travel,
    shape: PetShape,
    /// Display scale of the monitor under the pet.
    pub sf: f32,
    /// Pet window size and solid body box inside it.
    pub win: (f32, f32),
    pub body: (f32, f32, f32, f32),
    /// Corner of the pet window.
    pub pos: (f32, f32),
    pub vel: (f32, f32),
}

impl Craft {
    /// `rect` is the pet window on the screen; `sf` is used if its centre is on
    /// no monitor.
    pub fn new(travel: Travel, shape: PetShape, rect: Rect, sf: f32) -> Self {
        let win = (rect.w as f32, rect.h as f32);
        let mut craft = Self {
            pos: (
                (rect.x - travel.overlay.x) as f32,
                (rect.y - travel.overlay.y) as f32,
            ),
            travel,
            shape,
            sf,
            win,
            body: shape.body_in(win),
            vel: (0., 0.),
        };
        craft.sf = craft.travel.scale_at(craft.center()).unwrap_or(sf);
        craft
    }

    pub fn body_at(&self, (x, y): (f32, f32)) -> Extent {
        let (l, t, r, b) = self.body;
        Extent::new(l, t, r, b).moved(x, y)
    }

    pub fn center(&self) -> (f32, f32) {
        self.body_at(self.pos).center()
    }

    /// Corner of the pet window on the screen.
    pub fn screen_pos(&self) -> (i32, i32) {
        (
            self.travel.overlay.x + self.pos.0.round() as i32,
            self.travel.overlay.y + self.pos.1.round() as i32,
        )
    }

    pub fn flyer(&self) -> Flyer {
        Flyer {
            body: self.body_at(self.pos),
            vel: self.vel,
        }
    }

    /// The pet at its place, or at the closest one where it fits if it is
    /// inside something solid.
    pub fn free_flyer(&self) -> Flyer {
        let f = self.flyer();
        Flyer {
            body: self.travel.area.nearest(f.body, |_| true).unwrap_or(f.body),
            ..f
        }
    }

    /// Takes the position and speed of `f`, then the size and speed for the
    /// monitor it is now on.
    pub fn follow(&mut self, f: Flyer) {
        self.vel = f.vel;
        self.put(f.body);
        let center = self.center();
        let Some(scale) = self.travel.scale_at(center).filter(|s| *s != self.sf) else {
            return;
        };
        // Same apparent speed, and the size it has there, around its centre.
        let k = scale / self.sf;
        self.sf = scale;
        self.vel = (self.vel.0 * k, self.vel.1 * k);
        let (w, h) = self.shape.window(scale);
        self.win = (w as f32, h as f32);
        self.body = self.shape.body_in(self.win);
        let resized = self.body_at((0., 0.));
        let c = resized.center();
        let body = self
            .travel
            .fit(resized.moved(center.0 - c.0, center.1 - c.1));
        self.put(body);
    }

    fn put(&mut self, body: Extent) {
        self.pos = (body.l - self.body.0, body.t - self.body.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FlightRange;
    use crate::monitors::tests::owner;

    const PET: PetShape = PetShape {
        body: (30, 25, 163, 202),
        size: 0.8,
    };

    /// The owner's monitors with the portrait one at 150%.
    fn craft_at(x: i32, y: i32) -> Craft {
        let mut layout = owner();
        layout.0[1].scale = 1.5;
        let rect = layout.pet_rect(&PET, [x, y]);
        let travel = layout.travel(FlightRange::All, PET.body_at(rect));
        Craft::new(travel, PET, rect, 1.0)
    }

    #[test]
    fn crossing_to_a_bigger_scale_grows_the_pet_and_keeps_its_apparent_speed() {
        let mut c = craft_at(1500, 500);
        assert_eq!((c.sf, c.win), (1.0, (154., 166.)));
        c.vel = (1000., 0.);
        let mut changes = 0;
        for _ in 0..200 {
            let (sf, before) = (c.sf, c.center());
            let mut f = c.flyer();
            f.advance(&c.travel.area, c.sf, 0.004);
            c.follow(f);
            assert!(c.travel.area.contains(c.body_at(c.pos)), "{:?}", c.pos);
            if c.sf != sf {
                changes += 1;
                // Around its centre: no jump (one step of movement).
                assert!((c.center().0 - before.0).abs() < 5.);
            }
        }
        assert_eq!(changes, 1, "no flicker at the border");
        assert_eq!((c.sf, c.win), (1.5, (230., 250.)));
        assert_eq!(c.vel, (1500., 0.));
        // And back.
        c.vel = (-1500., 0.);
        for _ in 0..200 {
            let mut f = c.flyer();
            f.advance(&c.travel.area, c.sf, 0.004);
            c.follow(f);
        }
        assert_eq!((c.sf, c.win, c.vel), (1.0, (154., 166.), (-1000., 0.)));
    }

    #[test]
    fn growing_next_to_an_edge_stays_inside_and_on_the_new_monitor() {
        // Crossing right at the primary's floor and just under its top.
        for y in [1032 - 162, -18] {
            let mut c = craft_at(1700, y);
            c.vel = (1500., 0.);
            for _ in 0..300 {
                let mut f = c.flyer();
                f.advance(&c.travel.area, c.sf, 0.004);
                c.follow(f);
                assert!(c.travel.area.contains(c.body_at(c.pos)), "{y}: {:?}", c.pos);
            }
            assert_eq!(c.sf, 1.5, "{y}");
            assert!(c.center().0 > 1920., "{y}");
        }
    }
}
