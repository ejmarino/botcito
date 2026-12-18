//! "Come here": the assistant glides to the mouse and rests when it arrives.

use action_plugin::pet_space::flight::Craft;
use action_plugin::{Circle, Drawing, End, Input, Interaction, Start, Step, hsla, math};

action_plugin::plugin!(ComeHere);

struct ComeHere {
    /// The assistant: its place and speed, and the walls around it.
    craft: Craft,
    /// The two settings of plugin.json.
    speed: f32,
    trail: bool,
    /// Where it has been, and when.
    dots: Vec<(f32, f32, f64)>,
    /// When it got to the mouse.
    arrived: Option<f64>,
}

impl Interaction for ComeHere {
    fn start(start: Start) -> Self {
        let mut craft = start.craft();
        // It may be partly off the screen: start from the nearest free place.
        craft.follow(craft.free_flyer());
        ComeHere {
            craft,
            speed: start.settings.number("speed"),
            trail: start.settings.toggle("trail"),
            dots: Vec::new(),
            arrived: None,
        }
    }

    fn tick(&mut self, input: &Input) -> Step {
        let center = self.craft.center();
        let to = (input.cursor.0 - center.0, input.cursor.1 - center.1);
        let far = math::hypot(to.0, to.1);
        // Distances and speeds are for a monitor at 100%: `sf` is its scale.
        let sf = self.craft.sf;
        let close = far < 60. * sf;
        let speed = if close { 0. } else { self.speed * sf };
        // Change the speed little by little, so that it glides.
        let k = (input.dt * 6.).min(1.);
        self.craft.vel.0 += (to.0 / far.max(1.) * speed - self.craft.vel.0) * k;
        self.craft.vel.1 += (to.1 / far.max(1.) * speed - self.craft.vel.1) * k;

        // Move, bouncing off the edges, and take the size of the monitor it is on.
        let mut flyer = self.craft.flyer();
        flyer.advance(&self.craft.travel.area, sf, input.dt);
        self.craft.follow(flyer);

        self.dots.push((center.0, center.1, input.time));
        self.dots.retain(|dot| input.time - dot.2 < 0.6);

        let mut step = Step::at(&self.craft, "come_here_glide", input.time);
        if !close {
            self.arrived = None;
        } else if input.time - *self.arrived.get_or_insert(input.time) > 1. {
            step.end = Some(End::Rest);
        }
        step
    }

    fn draw(&self, time: f64, scale: f32, out: &mut Drawing) {
        if self.trail {
            for (x, y, since) in &self.dots {
                let age = ((time - since) / 0.6) as f32;
                out.circle(Circle {
                    x: *x,
                    y: *y,
                    size: 14. * scale * (1. - age).max(0.),
                    fill: hsla(0.55, 0.9, 0.6, 0.5),
                    ..Circle::default()
                });
            }
        }
        out.assistant();
    }
}
