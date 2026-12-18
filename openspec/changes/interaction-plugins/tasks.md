# Tasks

Approved by the owner on 2026-12-17, with WebAssembly and without a confirmation for external plugins. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never close the owner's Botcito, touch `E:\Development\botcito\target`, or test with the real `%APPDATA%\botcito`. Do not merge into main without approval.

## 1. Both modes without a window, still inside the app

- [x] 1.1 Make the workspace and move `monitors.rs` and `flight.rs` to `crates/pet-space` (design D12). Verify: all tests pass, and `cargo build` still builds the app alone.
- [x] 1.2 Separate phases, particles and drawing list of both modes from the view, taking the time, the mouse and the random seed as inputs (design D13, step 1). Verify: the existing tests pass unchanged.
- [x] 1.3 Use `libm` in `pet-space` and in both modes (step 2). Verify: a test against the Windows functions, with the assistant never more than 0.1 px away in the test scripts.
- [x] 1.4 Record the scripts (step 3) into test files. Verify: replaying them twice gives the same result, and changing one constant makes the test fail.

## 2. Running a plugin

- [x] 2.1 Add `crates/action-plugin` with the data types, the trait and the exports (design D4). Verify: unit tests that write and read each type, and a minimal plugin that builds for WebAssembly.
- [x] 2.2 Add `src/interactions/` with loading, calls and limits on `wasmi` (design D1, D4). Verify with small hostile modules: endless loop, crash, too much memory, an import, a missing export, a pointer outside its memory, a list that is too long.
- [x] 2.3 Check every answer and guarantee the end (design D3). Verify with unit tests for each of the 7 rules, with `NaN`, infinite and very large values, and a random plugin over every monitor layout of the existing tests: the body is never outside the area.
- [x] 2.4 One overlay view that draws any plugin's list. Verify: screenshots of both modes next to today's.

## 3. The two plugins

- [x] 3.1 Move the slingshot to `action-plugins/slingshot`. Verify: its recordings are identical as native code and through `wasmi`.
- [x] 3.2 Move "Agarrame si podés" to `action-plugins/catch-me`. Verify: the same, plus its existing tests (corners, take-off, distance, range).
- [x] 3.3 Remove `src/slingshot.rs` and `src/stalked.rs`, and take the 8 actions from the manifests (design D5). Verify: no plugin id in the app's code except the default and the conversion, and both bundled `animations.json` load with no warnings.
- [x] 3.4 Make `BOTCITO_THROW` and `BOTCITO_CATCH` a pretend mouse. Verify: measure the frame rate of a throw and of aiming, over both monitors and over one, before and after. If it is under 55, stop and report.

## 4. Finding

- [x] 4.1 Read manifests from both folders (design D5, D6). Verify with unit tests for each row of the D6 table, language fallback, every type of setting, and an action name already in use. A test requires every language in the bundled manifests.
- [x] 4.2 External plugins available when found (design D7), and files read again when they change (D6). Verify with unit tests: listed as external and usable, the active one unchanged, changed files, and a failure cleared by new files.
- [x] 4.3 Actions of plugins in the recipes and in the copy for the user (design D14). Verify with unit tests: overrides by name, shared and repeated names, columns that are not drawn, the copy with and without a plugin, and an existing copy that stays as it was.

## 5. Choosing

- [x] 5.1 Add the new settings and convert the old ones (design D8). Verify with unit tests: each row of the proposal's table, every other value kept, and a round trip.
- [x] 5.2 One set of keys for the press, and the chat ignoring it (design D9, D11). Verify with unit tests of the rule for each row of the D11 table.
- [x] 5.3 The list on the right button (design D10). Verify by running it: choose, click outside, Escape, asleep, walking home, on both monitors, and near the edges. The assistant keeps animating while it is open. Done by script: choosing, Escape, the options line, the focus going back, and the animation. With real presses: 8.5 and 8.7.
- [x] 5.4 The Interactions tab, and the old rows out of General. Verify: screenshots in both languages and themes, with a bundled plugin, an external one, a failed one and a duplicate.

## 6. Build, installer and documents

- [x] 6.1 Add `scripts/build-plugins.ps1`, the WebAssembly target in `rust-toolchain.toml`, and both in `build.ps1`. Verify: `setup.ps1 -Check` reports the target, and a clean build puts both plugins next to the program.
- [x] 6.2 Installer: install `action-plugins`, deleting the old folder first. Verify: build it and look at what it contains. Installing it is a manual check, because it closes the owner's Botcito and replaces the installed version.
- [x] 6.3 Write `docs/action-plugins.md` with a complete small example, and update `README.md` (how to build everything), `PRODUCT.md` and `docs/pet-recipes.md`. Verify: follow the document from zero with a new plugin, in a folder outside the repo, and it works.

## 7. Final check

- [x] 7.1 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` and `openspec validate interaction-plugins --strict`. Verify: all pass with no warnings.
- [x] 7.2 Write the list of manual checks for the owner: both modes on both monitors, each key combination of D9 including Win, and the focus of the app in front when the list opens.

## 8. Manual checks for the owner

Use `E:\Orca-WorkTrees\botcito\interaction-plugins\target-worker\release\botcito.exe` with your Botcito closed, because only one runs at a time. It uses your real settings. To try it apart from them, set `APPDATA` to an empty folder in a terminal and start it there.

- [ ] 8.1 Start it and open Options, **Interacciones**. Expected: the keys you had for the slingshot, the slingshot active, and the speed, propulsion, reach and trajectory you had.
- [ ] 8.2 Hold Ctrl, press the assistant, pull and let go. Do it on both monitors, also to a side, up and against the floor. Expected: the slingshot of always, with the same feeling. Let go of Ctrl while pulling. Expected: cancelled.
- [ ] 8.2b Throw it gently so that it lands without hitting an edge hard (no sparks). Expected: it lands with its normal face, not the sad one. Throw it hard against a wall. Expected: sparks, and the sad face when it lands.
- [ ] 8.3 Press it in the air. Expected: it follows the mouse like a normal drag.
- [ ] 8.4 Hold Alt and press the assistant. Expected: a plain click or drag, nothing else.
- [ ] 8.5 Hold Ctrl and press the **right** button on the assistant. Expected: the list, with the slingshot marked. Click outside, and then open it again and press Escape. Expected: it closes and nothing changes. Say if it bothers you that the program in front loses the focus while the list is open.
- [ ] 8.6 Open the list and choose "Agarrame si podés". Expected: nothing starts, and Options shows it as active if the tab is open. Ctrl + left button starts it. Chase it on both monitors and into corners, with the three propulsions. Expected: as always. Press on it after the first second. Expected: you catch it.
- [ ] 8.7 Open the list with the assistant asleep, walking home, and near each edge of both monitors. Expected: it goes on sleeping or walking, it keeps moving while the list is open, and the list is whole on the screen. Without the keys, the right button does nothing.
- [ ] 8.8 Open the chat and press the assistant in it with Ctrl held, with each button. Expected: nothing, and the chat stays open. Minimize the chat and repeat. Expected: as on the desktop.
- [ ] 8.9 In the tab, try other keys: Alt, Shift, Win, Ctrl + Alt and Ctrl + Shift, with each button. Expected: they work. Say if letting go of Win opens the Start menu, if letting go of Alt marks the menu of the program in front, or if it closes the list. Turn them all off. Expected: no press starts anything, and the tab says so.
- [ ] 8.10 Choose "Quedarse en su monitor" and throw and chase near the border between monitors. Expected: it stays.
- [ ] 8.11 Follow `docs/action-plugins.md` with the example. Expected: "Vení para acá" is in the list without restarting Botcito. Choose it and start it: it comes to the mouse. Change the `0.55` of `fill` in `src/lib.rs` to `0.0`, run `install.ps1` again and start it. Expected: a red trail, without opening Options.
- [ ] 8.12 While a throw is in the air, choose **Traer al asistente** in the tray. Expected: it appears in its corner. Disconnect monitor 2 during a throw there. Expected: it appears on monitor 1.
- [ ] 8.13 In Options, Asistentes, press **Editar animaciones**. Expected: the `slingshot_*` and `stalked_*` actions are there as before, and if you had changes, they are kept and still apply.
- [ ] 8.14 Run `dist\botcito-setup-0.1.0.exe` over your current version. Expected: it works as in 8.1, and the two interactions are in `%LOCALAPPDATA%\Programs\Botcito\action-plugins`. This one closes your Botcito and replaces the installed version.
