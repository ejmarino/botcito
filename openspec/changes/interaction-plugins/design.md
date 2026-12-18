# Design

## Context

See `proposal.md` for today's wiring. Facts from the code that shape this design:

- The physics of both modes is already apart from the window: `monitors.rs` and `flight.rs` have no gpui or Win32 types, and `stalked::Escape` runs without a window. The particles and the phases of both modes are still mixed with the view and the clock.
- Everything both modes draw is one of three things: a circle with optional border and soft glow, a straight line, or the assistant.
- `overlay::Catcher` grabs the assistant with a press. `Outcome` gives it back. Both are shared already.
- While aiming, the slingshot lets the assistant go outside the allowed area, for example over the taskbar, because the user is holding it.
- `assets/pets/*/animations.json` and users' files already use the names `slingshot_*` and `stalked_*`.

Checked again after `assistants-tab` was merged:

- Options has a `Tab` with General and Assistants, each with its own scroll. Interactions is the third one.
- "Edit animations" writes a full copy of what the assistant plays, next to `animations.base.json`, the original of that moment. Only what differs from the base counts as the user's. See D14 for the actions of plugins.
- Size and animation speed limit can be different for one assistant (`Prefs`). The slingshot uses the assistant's speed limit, and "Agarrame si podés" still reads the general one. Both plugins receive the assistant's. For an assistant without its own limit it is the same number.
- A bundled folder next to the program already exists for the assistants (`pets`), copied by `build.rs` and by the installer.

## Goals / Non-Goals

**Goals:**
- A plugin that is wrong in any way costs the user one interaction, never Botcito or the assistant.
- An interface small enough to keep for years.
- The bundled plugins use nothing that an external one could not.

**Non-Goals:** see `proposal.md`.

## Decisions

### D1. WebAssembly with `wasmi`, and no imports
Measured with a prototype on the owner's computer (release builds, 6000 frames of 16 ms, the real `Escape`, 128 particles, each read back by the host as 64-byte records):

| Way | Mean | 99% under | Worst | Added to the program |
|-----|------|-----------|-------|------|
| Native, for comparison | 1.6 to 4 µs | 2 to 8 µs | 168 µs | |
| DLL, C interface | 1.7 µs | 2.1 µs | 56 µs | about 0 |
| Separate program, pipes | 27 µs | 63 µs | 3258 µs | about 0 |
| `wasmi` 2.0.6, interpreter, with the time limit on | 34 µs | 49 µs | 340 µs | 2.0 MB |
| `wasmtime` 51.0.1, compiles the plugin | 3.4 µs | 4 µs | 117 µs | 11.1 MB |

Trajectory preview, 1000 steps per drawn frame: native 0.13 ms, `wasmi` 1.1 ms (99% under 1.5 ms).

Failures tried: a wrong memory write and a `panic!` in the DLL ended the host process, and an endless loop hung it until it was killed. In both WebAssembly engines the same three came back as an error and the host went on. `wasmi` stopped the loop after 8 to 11 ms with a limit of 20 million units.

`wasmi` is enough: it adds a fifth of `wasmtime`'s size, has 32 crates in the lock file instead of 107, loads a plugin in about 1 ms instead of 62 ms, and does not generate machine code. The interface does not depend on the engine, so it can be changed later without touching any plugin.

A WebAssembly module can only reach what it imports. **Version 1 offers no imports at all, and a module that asks for one is refused.** So a plugin receives numbers and returns numbers. This is easier to trust than a list of permissions.

*DLL*: the fastest by far, but speed does not decide here. Rust has no stable ABI, so a plain Rust DLL would need Botcito's exact compiler and crates. A C interface solves that and leaves the two real problems: it shares Botcito's memory and has the user's full rights.
*Separate program*: survives crashes, but also has the user's full rights unless each one is put in a Windows sandbox, and it is the hardest one to write and to install.

### D2. Who does what

| Botcito | Plugin |
|---------|--------|
| Opens and closes the overlay, hides and shows the assistant | Phases of the interaction |
| Reads the mouse and the keys | Forces and movement |
| Monitors, scale, allowed area, range setting | Bouncing, with `pet-space` or its own code |
| Draws, from the plugin's list | Says what to draw |
| Chooses the frame, from the assistant's recipes | Says which action, and how far along |
| Grabbing, "bring back", monitor changes, limits | Says when it has ended and how |
| Valid place at the end, saving it, walking home | |

### D3. Guarantees that do not depend on the plugin
On every step, Botcito checks the answer before using it:

1. Position, speed and scale must be real numbers, and the scale must be that of one of the monitors.
2. The body must be inside the allowed area. If not, it is moved to the nearest place inside. The exception is while the plugin says that the assistant is in the user's hand, as in aiming, **and** the button that started the interaction has not been released since: then it may go anywhere in the overlay and a little outside.
3. The assistant is always drawn, opaque and in its real size. If the list does not include it, it goes on top.
4. A new press on it grabs it and ends the interaction. A plugin can ask to ignore presses for at most the first second (`grab_after_ms`, today's rule in "Agarrame si podés"), and choose how far around the body a press counts (`grab_margin`, 0 to 20 px: today 8 in the slingshot and 4 in the other).
5. "Bring the pet back" and monitor changes end it, as today.
6. If the assistant has not moved for 30 seconds and no button is held, it ends there.
7. Where it ends goes through the same `user_place` rule as a drop, so it is always reachable. So does the point it walks to. Today that one is not checked, and a launch from the very edge could leave the assistant almost hidden.

Any failure (error, time limit, invalid answer) ends the interaction at the last valid place. The plugin is marked as failed, with the reason in the tab, and does not start again until the user presses "Try again", its files change or Botcito restarts.

### D4. Interface, version 1
The module exports its memory and these functions. `crates/action-plugin` hides all of it: a plugin author writes a `trait Interaction { start, tick, draw }` in plain Rust. Every field is described in `docs/action-plugins.md`.

| Export | When | Data |
|--------|------|------|
| `botcito_api() -> u32` | On load | `1` |
| `botcito_alloc(len) -> ptr` | Before passing data | |
| `botcito_start(ptr, len)` | Once, on the press | JSON: assistant (place, body, size, solid pixels), monitors, allowed area, cursor, settings, random seed, animation speed limit |
| `botcito_tick(ptr) -> ptr` | Every 8 ms | In: seconds since the start and since the last step, cursor, left button held, keys held. Out: position, scale, name of the action and its progress, in the user's hand or not, end |
| `botcito_draw(ptr) -> ptr` | Every drawn frame | In: seconds since the start, scale of the overlay. Out: a list of 80-byte records (circle, line, assistant), drawn in order |

Positions are pixels from the corner of the overlay, as in today's code. An end is one of: cancelled (as if nothing had happened), rest here, get up here, or get up and walk to a point. The last two are today's two choices after a launch. An action goes by its name, and Botcito's own ones (`rest`, `wave`, `walk_right`...) can be used too. Its progress is in seconds, or in frames for the ones that advance with the speed. The speed of the assistant is not returned, because Botcito has no use for it. The records grew from the 64 bytes of the prototype to keep every colour exact. The plugin learns whether the keys are held, not which ones. `tick` and `draw` are separate because today's modes also move every 8 ms and draw when the screen asks.

Limits per call, also while loading: 20 million units of work (about 10 ms here, when a normal step takes 0.03 ms), 16 MB of memory, 2000 records. A file can't be bigger than 4 MB. Work limits count instructions, not time, so they do not depend on how busy the computer is.

### D5. The manifest
```json
{
  "api": 1,
  "id": "catch-me",
  "version": "1.0.0",
  "author": "Botcito",
  "name": { "en": "Catch me if you can", "es": "Agarrame si podés" },
  "description": { "en": "It runs away from the mouse.", "es": "Se escapa del mouse." },
  "grab_after_ms": 1000,
  "grab_margin": 4,
  "settings": [
    { "key": "speed", "type": "number", "min": 25, "max": 300, "step": 25, "default": 100, "unit": "%",
      "name": { "en": "Escape speed", "es": "Velocidad de escape" } },
    { "key": "propulsion", "type": "choice", "default": "gas",
      "name": { "en": "Escape propulsion", "es": "Propulsión del escape" },
      "options": [
        { "value": "gas", "name": { "en": "Gas jets", "es": "Chorros de gas" } },
        { "value": "fire", "name": { "en": "Fire", "es": "Fuego" } },
        { "value": "bubbles", "name": { "en": "Bubbles", "es": "Burbujas" } } ] }
  ],
  "actions": {
    "stalked_thrusters": { "row": "jumping", "loop": [[1, 180], [2, 260], [3, 180], [2, 260]],
                           "skip_missing": true }
  }
}
```
- Settings have three types, `toggle`, `choice` and `number`, which are the three controls Options already has. A saved value that is no longer valid becomes the default. Values are read when an interaction starts.
- Plugin texts are in its manifest and not in `locales/`, because Botcito can't know them beforehand. The language falls back to English and then to the id. A test requires every language of `locales/` in the bundled manifests. Everything else in the tab is in the locale files.
- `actions` are the plugin's default recipes, in the format of `animations.json`. An assistant can override them by name, as today. See D14.

### D6. Finding plugins
Subfolders with a `plugin.json`, first the bundled folder and then the user's, by folder name. Read at startup, when the tab opens, and when the right-button list opens. The module is checked when found, because the list has to say what is wrong, but none of its code runs until it is used. If the files of the active one changed since the last look, they are read again on the press, so whoever is writing a plugin can copy it and try it.

| Case | Result |
|------|--------|
| Newer `api` than Botcito knows | Listed, can't be used: "needs a newer Botcito" |
| `api` no longer supported | Listed, can't be used: "made for an older Botcito" |
| Bad manifest, no `plugin.wasm`, bad module, missing exports, or it asks for imports | Listed with the reason, can't be used |
| Same id twice | The first one is used, so an external plugin can't replace a bundled one. The other is listed as a duplicate |
| The active one is missing, can't be used or failed | The choice is kept and the tab says so. Keys + press act as a plain press |

`api` goes up only for changes that break existing plugins. Additions use new optional manifest fields and new optional exports.

### D7. External plugins are available at once
Decided by the owner: no confirmation, no off state and no remembered hash. A valid plugin in `%APPDATA%\botcito\action-plugins` is in the tab and in the right-button list as soon as it is found, marked as external, with its author. It is not chosen by itself: the user makes it active, like any other.

What protects Botcito does not depend on asking: no imports (D1), limits on every call (D4), a check of every answer (D3), and a failed plugin is stopped and marked. The risk that stays is a plugin that draws something annoying, and one press on the assistant ends it.

*Alternative, recommended at first and not chosen*: ask once, and again if the files change.

### D8. Settings and moving from the old ones
```json
"interaction_keys": { "ctrl": true, "alt": false, "shift": false, "meta": false },
"active_interaction": "slingshot",
"interaction_settings": { "slingshot": { "return_home": true, "trajectory": true },
                          "catch-me": { "speed": 100, "propulsion": "gas" } }
```
A file without `interaction_keys` is converted as it is read, with the table in the proposal. `slingshot_range` keeps its name: it belongs to Botcito, because Botcito owns the area, and it applies to every interaction. Its choice moves to the new tab. The other old keys are not written again. What "Agarrame si podés" already converts from older files (`stalked_clicks`, `stalked_effect`, the same keys for both) is applied first. These settings are the same for every assistant: the ones that an assistant can have for itself in `animations.json` don't change. Going back to an older Botcito works, with its default keys.

### D9. Keys and buttons
The keys must match exactly, as today. With none chosen, interactions are off, including the list.

| Combination | What else uses it |
|-------------|-------------------|
| Ctrl + left or right button | Nothing on this window. Recommended |
| Alt + left or right button | Window tools such as AltSnap move and resize with them. Releasing Alt can highlight the menu of the app in front |
| Shift | Pressing it five times opens Sticky Keys |
| Ctrl + Alt | AltGr counts as both on Spanish and other keyboards |
| Ctrl + Shift, Alt + Shift | Switch the keyboard layout if there is more than one |
| Win | Releasing it may open Start. To be tried by hand |

The tab shows one line of advice for Alt and Win. It does not forbid them.

### D10. The list on the right button
A native Windows menu made with `tray-icon`, already in use for the tray: one line per usable interaction with a mark on the active one, a separator, and "Interaction options...". Choosing an interaction only makes it active, as the owner described. It starts with the next keys + left button.

A native menu needs the focus to close when clicking outside, so the app in front loses it for that moment. The menu runs its own message loop, so it has to be opened outside gpui's update, like the chat's restore. A menu drawn by Botcito would avoid the focus change, but needs its own handling of closing, keyboard and screen edges.

### D11. What happens when

| Situation | Keys + left | Keys + right |
|-----------|-------------|--------------|
| Resting | Starts the active one | Opens the list |
| Asleep | Starts it, as today | Opens the list and it goes on sleeping |
| Walking home | Stops the walk and starts, as today | Opens the list and it goes on walking |
| During an interaction | Grabs it, as any press | Nothing |
| Being dragged | Nothing | Nothing |
| Chat open | Nothing, and the chat stays open | Nothing |
| Chat minimized | As resting | As resting |

One difference from today: with the chat open, Ctrl + press on the assistant closes it, because only the keys of "Agarrame si podés" are ignored there. Now the keys always mean "interaction", so they are ignored.

### D12. Where the code goes
```
Cargo.toml                    workspace; `cargo build` still builds only the app
crates/pet-space/             monitors.rs and flight.rs, used by the app and by plugins
crates/action-plugin/         helper crate: trait, data types, exports, random numbers
action-plugins/slingshot/     plugin.json, src/lib.rs
action-plugins/catch-me/      plugin.json, src/lib.rs
```
`cargo xtask plugins` (a small program in `xtask/`, also behind `scripts/build-plugins.ps1`) builds them for `wasm32-unknown-unknown` and puts each one in `action-plugins\<id>\`, next to the built program. It takes a profile and respects `CARGO_TARGET_DIR`. `cargo xtask build` and `build.ps1` call it, and the installer copies the folder, deleting the old one first. With `cargo run` alone and no plugins built, Botcito works without interactions and the tab says where it looked. The folder of an external plugin is exactly the same thing, so copying a bundled one with another id is a good start for a new one.

### D13. Proving that the modes stay the same
The order of the work gives the proof:

1. While still inside the app, take the clock, the mouse and the random seed out of both modes, so they run without a window. The existing tests must pass unchanged.
2. Use the `libm` crate for `exp`, `sin`, `cos` and `hypot`, which is what WebAssembly uses. In the prototype, changing Windows' functions for these moved the assistant at most 0.009 px in 96 simulated seconds.
3. Record what both modes do in a set of scripts with a fixed seed: position, speed, frame, drawing list and ending of every step. The scripts cover a short pull, keys released, throws in several directions, both ranges, two scales, each propulsion, a chase, corners, and being left alone.
4. Move the code to the plugins. The recordings must come out **identical**, both as native code and through `wasmi`. The prototype already gave identical bits in the physics.
5. Play both modes and compare the frame rate with today's 58 fps over two monitors.

Done, with this result:

- 46 scripts (16 of the slingshot, 30 of "Agarrame si podés") are in `action-plugins/recordings`. The plugins give the same bits as native code and through `wasmi`, and the checks of D3 change none of their answers.
- The original code, from the commit before this change, was also run with the same scripts, replacing only its clock, its mouse and its window. With the same math functions, the positions, scales and number of shapes are identical in all 46, compared every 20 steps. With `libm` the assistant moves less than 0.01 px in 44 of them. In the other two, where the mouse sits exactly on the centre of the assistant, a hair decides where it runs, so the way is another one, as it already was from one time to the next. In some runs the gas has a few puffs more or fewer.
- The picture while aiming has no different pixel between the old program and the new one.

| | Before | After |
|---|---|---|
| Aiming over both monitors, 5 s | 58.0 and 58.3 fps | 58.4 and 58.5 fps |
| Flying over both monitors | 59.9 fps | 59.9 fps |
| Escaping over both monitors | 57.3 and 58.3 fps | 58.6 and 58.8 fps |
| `botcito.exe` | 22.2 MB | 23.8 MB |
| The two plugins | | 0.4 MB |

The most work in one call is 14.5% of the limit, for the dotted preview. Each plugin takes about 200 KB, more than the 52 KB of the prototype, because it reads the start as JSON.

The debug variables `BOTCITO_THROW` and `BOTCITO_CATCH` stay. They become a pretend mouse in Botcito, so plugins have no test code.

### D14. Animation actions of plugins
`recipes.rs` keeps only Botcito's own actions. Those of plugins are known by name and come from the manifests, so `animations.json` files with `slingshot_*` and `stalked_*` work as they are.

- An action whose loop is a list of bare columns advances with the speed, as today's four flight and escape ones. The others take `[column, ms]`.
- Columns that the assistant's sheet does not have: skipped in the first kind and with `skip_missing`, which is what `stalked_thrusters` does today. Otherwise the last one drawn is shown, as in `slingshot_aim`.
- Two plugins may declare the same action with the same default, so a copy of a bundled plugin with another id works. With a different default, or with the name of one of Botcito's own, the plugin found later can't be used, and the tab says which name.
- The copy that "Edit animations" makes has the actions of every usable plugin. Installing or removing a plugin does not make the original "changed" in the sense of `assistants-tab`: only what is in the base and is different now counts. A file already edited is not touched, so a new plugin's actions have to be added by hand, as the guide says.
- An edited action of a plugin that is not installed is listed as unknown, with a text that says that its interaction may be missing.
- Recipes are resolved again when the plugins found change, once the assistant is not busy.

## Risks / Trade-offs

- [A slower computer] → a normal step uses 0.2% of a frame here, so ten times slower still fits. The preview would be the first to suffer, and it has its own switch.
- [A bug in `wasmi`] → the module has no imports, which leaves little to attack. The version is pinned like every other.
- [The interface turns out to be too small for someone's idea] → it can grow without breaking what exists (D6). Sound and text are left out on purpose.
- [A plugin draws something annoying over all the screens] → only during an interaction the user started, clicks pass through it, and one press on the assistant ends it.
- [`cargo build` no longer gives the whole app] → one script does, and the README says so.
- [The owner loses Alt] → it is in the table of the proposal and in the final report.

## Migration Plan

Settings are converted on the first start (D8). Assistants' `animations.json` files are valid as they are. To go back, install the previous version.

## Open Questions

None. The owner answered both: WebAssembly (D1), and external plugins without a confirmation (D7).
