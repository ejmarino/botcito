# Proposal

## Why

The slingshot and "Agarrame si podés" are part of the program: a new way to play with the assistant means changing Botcito itself, and each mode has its own keys and its own rows in Options. The owner wants these modes to be plugins, developed apart from the app and found by it in a folder, with one active interaction, one set of modifier keys and their own tab.

This change goes after `assistants-tab`, which makes the tabs.

## How it works today

| Part | Today |
|------|-------|
| Start | `PetView::on_press` (`src/pet_view.rs`) compares the keys held with two settings: `slingshot_keys` (Ctrl) and `catch_keys` (Alt). Exactly those keys start that mode. Options does not allow the same keys for both |
| Overlay | Each mode opens a transparent window over the monitors it may cross (`src/overlay.rs`), draws the assistant there and hides its own window |
| Every 8 ms | Each mode reads the mouse and the keys from Windows, moves the assistant (`src/flight.rs`), updates its particles and asks for a redraw |
| Where it can go | `src/monitors.rs` gives both modes the same area, with the range setting they share |
| Drawing | gpui code inside each mode: fork, rubber bands, dots, smoke, sparks, rings, gas, fire, bubbles |
| Animations | Four `slingshot_*` and four `stalked_*` actions, written in the list in `src/recipes.rs` |
| End | The overlay returns an `Outcome`, and `PetView` puts the assistant in a valid place, walks it home or goes on as a drag |
| Right button | Does nothing on the assistant. In the chat it copies a message, and the tray icon has its own menu |

What a mode needs from the app: position, size and body of the assistant, the monitors, the mouse, whether the keys are still held, its settings, the assistant's animations, and somewhere to draw.

## What Changes

- **Interactions are plugins**: a folder with `plugin.json` (name, author, version, settings) and `plugin.wasm` (the code). The slingshot and "Agarrame si podés" become the first two, in their own crates.
- **Two places**: `action-plugins` next to `botcito.exe` for the bundled ones, and `%APPDATA%\botcito\action-plugins` for the user's. The same code finds and runs both.
- **One active interaction, one set of keys**: Ctrl by default. Keys + left button down starts the active one. Keys + right button shows the list, and choosing one makes it the active one.
- **New tab "Interacciones" / "Interactions"**: active interaction, keys, how far it may go, and each detected plugin with its settings. The tab and the right-button list change the same setting.
- **Botcito stays in charge**: it owns the window, the mouse, the monitors, where the assistant may be, and the end. The user can always grab the assistant or use "bring back", whatever the plugin does.
- **Plugins from outside are available as soon as they are found**, marked as external and with their author. The owner chose this instead of a confirmation. Being available does not make one active: the user still chooses it.
- **Both modes behave the same as now.**

## The main decision: WebAssembly

A plugin is code, so the question is where that code runs. I built a throwaway prototype outside the repo with the real escape physics of "Agarrame si podés", 128 particles and its drawing list, and ran it in each way for 6000 frames. Times are for the work of one frame. A frame lasts 16,700 µs.

| | DLL | Separate program | **WebAssembly** |
|---|---|---|---|
| What it is | A Windows library loaded inside Botcito | Another `.exe` that talks with Botcito | A library in a portable format that Botcito runs in a closed box |
| Time per frame | 1.7 µs | 27 µs, with one pause of 3.3 ms | 36 µs (99% under 49 µs) |
| A bug in the plugin | Botcito closes (tried) | The other program closes | The interaction ends and Botcito goes on (tried) |
| An endless loop | Botcito hangs (tried) | Botcito has to notice and kill it | Stopped after about 10 ms (tried) |
| What a bad plugin can do | Anything you can: read files, use the internet | The same | Only compute and draw. It has no way to reach files, internet, keyboard or other programs |
| Added to Botcito (22 MB today) | Almost nothing | Almost nothing | 2 MB |
| Size of a plugin | 170 KB | 340 KB | 52 KB |
| Writing one | Rust or C, with care for memory | Any language, plus the conversation with Botcito | Rust with a small helper crate. Other languages that make WebAssembly also work |
| Compiler version | A plain Rust DLL needs exactly Botcito's compiler. A C interface avoids that | Does not matter | Does not matter |

**WebAssembly, approved by the owner.** All three are fast enough: the slowest uses about 0.2% of a frame. The difference is what happens when a plugin is bad. With a DLL, a stranger's mistake closes Botcito, and a stranger's bad intention has the whole computer. With WebAssembly neither is possible by design, and the 2 MB are the price. It is still what the owner asked for: a library, built apart, that Botcito finds in a folder.

The heaviest case is the slingshot's dotted line, which simulates up to 4 seconds of flight for every frame drawn: 1.1 ms (99% under 1.5 ms), against 0.13 ms as native code. It fits in a frame.

## What an existing user gets

| Their keys today | After the update |
|------------------|------------------|
| Ctrl slingshot, Alt "Agarrame si podés" (the defaults) | Ctrl, with the slingshot active. **Alt + press stops working**: "Agarrame si podés" is chosen with Ctrl + right button or in Options |
| Other keys for the slingshot | Those keys, with the slingshot active |
| Slingshot off, the other one on | The other one's keys, with it active |
| Both off | No keys: interactions are off |

Every other setting is kept: after a launch, trajectory, escape speed, propulsion and range.

## Capabilities

### New Capabilities
- `interaction-selection`: the keys, the active interaction, the right-button list, the tab and moving from the old settings.
- `interaction-plugin-packages`: folders, manifest, versions, duplicates, and how the bundled ones are built and installed.
- `interaction-runtime`: what Botcito keeps, what a plugin does, limits and failures, and the two modes staying the same.

### Modified Capabilities
<!-- None: openspec/specs/ is empty. This change replaces these requirements of changes that are done but not archived. `catch-me-mode`: "Start with keys and a press" (one set of keys for all), "Never the same keys as the slingshot" (no longer possible) and where its settings are. `multi-monitor`: where the range setting is. `pet-animation-recipes`: the `slingshot_*` and `stalked_*` defaults come from the plugins, with the same names and values. `assistant-animation-editing`: the copy that "Edit animations" makes also has the actions of the installed plugins, and installing or removing a plugin does not count as a change of the original. -->

## Impact

- The repo becomes a Cargo workspace: `botcito`, `crates/pet-space` (today's `monitors.rs` and `flight.rs`), `crates/action-plugin` (helper crate for plugins), `action-plugins/slingshot` and `action-plugins/catch-me`.
- `src/slingshot.rs` and `src/stalked.rs` leave the app. New `src/interactions/` finds, runs and draws plugins.
- `src/pet_view.rs`, `src/overlay.rs`, `src/config.rs`, `src/recipes.rs`, `src/recipe_copy.rs`, `src/app.rs`, `src/windows_ui.rs` and a new tab in `src/windows_ui/`, `src/chat/mod.rs`, locale files.
- New dependencies: `wasmi` 2.0.6 (an interpreter written in Rust, 32 crates in the prototype's lock file) and `libm` for the plugins.
- `rust-toolchain.toml` (the `wasm32-unknown-unknown` target, which `scripts/setup.ps1` already knows how to install), `scripts/build.ps1`, a new `scripts/build-plugins.ps1`, `installer/`.
- New `docs/action-plugins.md`: how to write one, with a complete example in `docs/action-plugin-example/`.

## Non-goals

- Interactions with the chat open.
- Plugins that make sound, show text or windows, read files or use the internet.
- A store, downloads or updates of plugins.
- Changing how the two modes play.
