# Writing an interaction plugin

An interaction is a way to play with the assistant: hold the keys (Ctrl by default), press the assistant, and it leaves its window for a while. The slingshot and "Catch me if you can" are two of them. Each one is a **plugin**, a folder with two files:

| File | What it is |
|------|------------|
| `plugin.json` | Name, author, settings and animations |
| `plugin.wasm` | The code, compiled to WebAssembly |

A plugin can be written and built apart from Botcito. Its code only computes: it receives where the mouse and the assistant are, and answers where the assistant goes and what to draw. It can't reach files, the internet, the keyboard or other programs.

## From zero to playing

You need a recent [Rust](https://rustup.rs) (tried with 1.99) and a copy of Botcito's source, because your plugin uses its helper crate, `crates\action-plugin`.

1. Add the WebAssembly target, once:

   ```powershell
   rustup target add wasm32-unknown-unknown
   ```

2. Copy the folder `docs\action-plugin-example` anywhere, for example to `C:\dev\come-here`.
3. In its `Cargo.toml`, put the path of the helper crate on your computer:

   ```toml
   action-plugin = { path = "C:/dev/botcito/crates/action-plugin" }
   ```

4. Build it and copy it to where Botcito looks for plugins:

   ```powershell
   powershell -ExecutionPolicy Bypass -File install.ps1
   ```

   The script builds with `cargo build --release --target wasm32-unknown-unknown`, and copies `plugin.json` and the `.wasm` file, renamed `plugin.wasm`, to `%APPDATA%\botcito\action-plugins\come-here`.
5. Hold Ctrl and press the **right** button on the assistant. "Come here" is in the list: choose it.
6. Hold Ctrl and press the **left** button on the assistant. It comes to the mouse.

Then change the code, run `install.ps1` again and press again. Botcito notices the new files by itself. To make your own plugin, change `name` in `Cargo.toml` and `id` in `plugin.json`.

If something is wrong, **Options → Interactions** says what. A plugin that fails while it runs is stopped, the assistant stays where it was, and the plugin does not start again until you press **Try again** or copy new files.

## The code

You write a type with three functions. This is the whole example:

```rust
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
```

| Function | When | What for |
|----------|------|----------|
| `start` | Once, at the press | Receives the assistant, the monitors, the mouse and the settings |
| `tick` | About every 8 ms | Moves on, and answers with a `Step` |
| `draw` | For each picture on the screen | Says what to draw |

All positions are in pixels from the top left corner of the overlay, the window that covers the monitors where the assistant may go. Multiply distances and speeds by `craft.sf` (the scale of its monitor), and the sizes of what you draw by `scale`.

**Moving.** `start.craft()` gives a `Craft` that knows the walls. Change `craft.vel`, and then `flyer()`, `advance` and `follow` move it, bounce it and give it the size of the monitor it is on. You can also move it in your own way and answer with any position.

**The `Step`.** `Step::at(&craft, action, progress)` says where the assistant is and which animation it plays. `progress` is the time in seconds since the animation started. For an animation that advances with the speed, it is the number of the frame. These two fields are optional:

- `in_hand: true`: the user is still holding the assistant, as when aiming the slingshot, so it may go outside the allowed area. It only counts until the button of the first press is released.
- `end`: the interaction is over. `End::Cancelled` puts the assistant back where it was, `End::Rest` leaves it where it is, `End::GetUp` too but with a jump, and `End::WalkTo(x, y)` makes it walk until the corner of its window is there.

**Drawing.** `out.circle`, `out.line` and `out.assistant`, each one over the ones before. A circle can have a border and a soft `glow`, and `Circle::puff` makes smoke.

**Numbers.** Use `start.rng()` for random numbers and `action_plugin::math` for `sin`, `cos`, `exp`, `hypot` and `powf`, so a plugin gives the same result in a test as in Botcito. For the time, use `input.time`: there is no clock.

## `plugin.json`

```json
{
  "api": 1,
  "id": "come-here",
  "version": "1.0.0",
  "author": "Your name",
  "name": { "en": "Come here", "es": "Vení para acá" },
  "description": {
    "en": "It comes to the mouse, and rests when it gets there.",
    "es": "Viene hasta el mouse, y descansa cuando llega."
  },
  "settings": [
    {
      "key": "speed",
      "type": "number",
      "min": 200,
      "max": 2000,
      "step": 200,
      "default": 800,
      "name": { "en": "Speed", "es": "Velocidad" }
    },
    {
      "key": "trail",
      "type": "toggle",
      "default": true,
      "name": { "en": "Leave a trail", "es": "Dejar una estela" }
    }
  ],
  "actions": {
    "come_here_glide": { "row": "jumping", "loop": [[1, 200], [2, 200]] }
  }
}
```

| Field | Meaning |
|-------|---------|
| `api` | Version of the interface: `1` |
| `id` | Lower-case letters, digits and `-`, at most 40. It has to be different from every other plugin |
| `version`, `author` | Texts shown in Options |
| `name`, `description` | In each language. English (`en`) is needed, and it is used where a language is missing. The description is optional |
| `grab_after_ms` | Optional. The user can't grab the assistant during the first milliseconds, at most 1000. By default, 0 |
| `grab_margin` | Optional. How far around the assistant a press still grabs it, 0 to 20 px. By default, 8 |
| `settings` | Optional. What Options shows under the plugin, at most 20 |
| `actions` | Optional. Animations of its own |

**Settings.** Each one has a `key`, a `name` and a `type`. The code reads them in `start` with the function of that type.

| `type` | Other fields | In the code |
|--------|--------------|-------------|
| `toggle` | `default`: `true` or `false` | `start.settings.toggle("key")` |
| `number` | `min`, `max`, `step`, `default`, and an optional `unit` such as `"%"` | `start.settings.number("key")` |
| `choice` | `default`, and `options`: a list of `{ "value": "...", "name": { "en": "..." } }`, at most 8 | `start.settings.choice("key")` |

**Animations.** The format is the one of [animations.json](pet-recipes.md): a row of the spritesheet and its frames.

- `[[1, 200], [2, 200]]` is a list of frames with their milliseconds. A list of columns alone, such as `[0, 1, 2, 3]`, advances with the speed.
- With `"skip_missing": true`, columns that a spritesheet does not have are skipped. Without it, its last one is shown.
- Anyone can change your animations for one assistant, by their names, in its `animations.json`. So choose names that nobody else would: start them with the id of your plugin. For someone who already had their own `animations.json`, the new names have to be added by hand.
- Botcito's own animations (`rest`, `wave`, `wake`, `sleep`, `walk_right`, `drag_left`...) can be used without declaring them. Declaring one of those names is an error. So is declaring a name of another plugin with other frames.

## What Botcito always does

- The assistant is always drawn, opaque and in its real size, and within the area chosen in **How far it can go**. A position outside is moved to the nearest one inside.
- A press on the assistant grabs it and ends the interaction. So do **Bring the assistant back** and a change of the monitors.
- If the assistant does not move for 30 seconds and no button is held, the interaction ends.

These mistakes stop a plugin:

| Mistake | Limit |
|---------|-------|
| A call that takes too long | 20 million units of work, about 10 ms |
| Too much memory | 16 MB |
| Too many shapes in a picture | 2000 |
| A `panic!`, or any other error of the code | |
| A position, scale or size that is not a number, a scale that no monitor has, or an animation that does not exist | |

`plugin.wasm` can't be bigger than 4 MB.

## Without the helper crate

Any language that makes WebAssembly works. The module **can't import anything**, and has to export its memory as `memory` and these functions. Every value is a 32-bit integer.

| Function | What it does |
|----------|--------------|
| `botcito_api() -> version` | Returns `1` |
| `botcito_alloc(size) -> address` | Memory where Botcito can write. It is asked for three times, at the start |
| `botcito_start(address, size)` | The start, as JSON (UTF-8) |
| `botcito_tick(address) -> address` | Receives an input and returns a step |
| `botcito_draw(address) -> address` | Receives a view and returns a list of shapes |

What they return has to stay in its place until the next call. Numbers are little endian: `f` is a 32-bit float, `d` a 64-bit float and `u` a 32-bit unsigned integer, with their byte position.

| Block | Bytes | Contents |
|-------|-------|----------|
| Input | 24 | 0 `d` seconds since the start, 8 `f` since the last step, 12 `f` and 16 `f` mouse, 20 `u` 1 if the left button is held + 2 if the keys are |
| Step | 48 | 0 `d` progress, 8 `f` and 12 `f` position, 16 `f` scale, 20 `u` address and 24 `u` length of the name of the animation (at most 64 bytes), 28 `u` 1 if it is in the hand, 32 `u` end (0 none, 1 cancelled, 2 rest, 3 get up, 4 walk), 36 `f` and 40 `f` where it walks to |
| View | 16 | 0 `d` seconds since the start, 8 `f` scale of the overlay |
| List | 8 | 0 `u` address of the first shape, 4 `u` how many |
| Shape | 80 | 0 `u` kind, and 19 `f`. Colours are hue, saturation, lightness and opacity, from 0 to 1 |

| Kind | Floats, from 1 |
|------|----------------|
| 1, circle | 1-2 centre, 3 diameter, 4-7 colour, 8 border, 9-12 its colour, 13-16 colour of the glow, 17 its blur, 18 how much bigger it is |
| 2, line | 1-2 from, 3 width, 4-7 colour, 8-9 to |
| 3, assistant | None |

The start is like this. `body` is the solid part of the assistant inside its cell of 192 x 208, `area` is how many solid pixels it has, and `max_fps` is the limit for animations that follow the speed (0 is none). The assistant fits where it is completely inside the union of `travel.area.rects`, given by their left, top, right and bottom.

```json
{
  "assistant": { "x": 900, "y": 1495, "w": 134, "h": 146, "body": [30, 25, 163, 202], "size": 0.7, "area": 14658 },
  "travel": {
    "overlay": { "x": 0, "y": -615, "w": 3000, "h": 1920 },
    "area": { "rects": [
      { "l": 0, "t": 615, "r": 1920, "b": 1647 },
      { "l": 1920, "t": 0, "r": 3000, "b": 1872 }
    ] },
    "monitors": [
      { "full": { "l": 0, "t": 615, "r": 1920, "b": 1695 }, "work_w": 1920, "scale": 1 },
      { "full": { "l": 1920, "t": 0, "r": 3000, "b": 1920 }, "work_w": 1080, "scale": 1 }
    ]
  },
  "scale": 1,
  "cursor": [970, 1575],
  "seed": 3735928559,
  "max_fps": 12,
  "settings": { "speed": 800, "trail": true }
}
```

`crates/action-plugin/src/abi.rs` has the same tables as code. Later versions of Botcito may add fields to the JSON, so ignore the ones you don't know.
