# Tasks

Approved by the owner on 2026-12-17, with WebAssembly and without a confirmation for external plugins. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never close the owner's Botcito, touch `E:\Development\botcito\target`, or test with the real `%APPDATA%\botcito`. Do not merge into main without approval.

## 1. Both modes without a window, still inside the app

- [ ] 1.1 Make the workspace and move `monitors.rs` and `flight.rs` to `crates/pet-space` (design D12). Verify: all tests pass, and `cargo build` still builds the app alone.
- [ ] 1.2 Separate phases, particles and drawing list of both modes from the view, taking the time, the mouse and the random seed as inputs (design D13, step 1). Verify: the existing tests pass unchanged.
- [ ] 1.3 Use `libm` in `pet-space` and in both modes (step 2). Verify: a test against the Windows functions, with the assistant never more than 0.1 px away in the test scripts.
- [ ] 1.4 Record the scripts (step 3) into test files. Verify: replaying them twice gives the same result, and changing one constant makes the test fail.

## 2. Running a plugin

- [ ] 2.1 Add `crates/action-plugin` with the data types, the trait and the exports (design D4). Verify: unit tests that write and read each type, and a minimal plugin that builds for WebAssembly.
- [ ] 2.2 Add `src/interactions/` with loading, calls and limits on `wasmi` (design D1, D4). Verify with small hostile modules: endless loop, crash, too much memory, an import, a missing export, a pointer outside its memory, a list that is too long.
- [ ] 2.3 Check every answer and guarantee the end (design D3). Verify with unit tests for each of the 7 rules, with `NaN`, infinite and very large values, and a random plugin over every monitor layout of the existing tests: the body is never outside the area.
- [ ] 2.4 One overlay view that draws any plugin's list. Verify: screenshots of both modes next to today's.

## 3. The two plugins

- [ ] 3.1 Move the slingshot to `action-plugins/slingshot`. Verify: its recordings are identical as native code and through `wasmi`.
- [ ] 3.2 Move "Agarrame si podés" to `action-plugins/catch-me`. Verify: the same, plus its existing tests (corners, take-off, distance, range).
- [ ] 3.3 Remove `src/slingshot.rs` and `src/stalked.rs`, and take the 8 actions from the manifests (design D5). Verify: no plugin id in the app's code except the default and the conversion, and both bundled `animations.json` load with no warnings.
- [ ] 3.4 Make `BOTCITO_THROW` and `BOTCITO_CATCH` a pretend mouse. Verify: measure the frame rate of a throw and of aiming, over both monitors and over one, before and after. If it is under 55, stop and report.

## 4. Finding

- [ ] 4.1 Read manifests from both folders (design D5, D6). Verify with unit tests for each row of the D6 table, language fallback, every type of setting, and an action name already in use. A test requires every language in the bundled manifests.
- [ ] 4.2 External plugins available when found (design D7), and files read again when they change (D6). Verify with unit tests: listed as external and usable, the active one unchanged, changed files, and a failure cleared by new files.
- [ ] 4.3 Actions of plugins in the recipes and in the copy for the user (design D14). Verify with unit tests: overrides by name, shared and repeated names, columns that are not drawn, the copy with and without a plugin, and an existing copy that stays as it was.

## 5. Choosing

- [ ] 5.1 Add the new settings and convert the old ones (design D8). Verify with unit tests: each row of the proposal's table, every other value kept, and a round trip.
- [ ] 5.2 One set of keys for the press, and the chat ignoring it (design D9, D11). Verify with unit tests of the rule for each row of the D11 table.
- [ ] 5.3 The list on the right button (design D10). Verify by running it: choose, click outside, Escape, asleep, walking home, on both monitors, and near the edges. The assistant keeps animating while it is open.
- [ ] 5.4 The Interactions tab, and the old rows out of General. Verify: screenshots in both languages and themes, with a bundled plugin, an external one, a failed one and a duplicate.

## 6. Build, installer and documents

- [ ] 6.1 Add `scripts/build-plugins.ps1`, the WebAssembly target in `rust-toolchain.toml`, and both in `build.ps1`. Verify: `setup.ps1 -Check` reports the target, and a clean build puts both plugins next to the program.
- [ ] 6.2 Installer: install `action-plugins`, deleting the old folder first. Verify: build it and look at what it contains. Installing it is a manual check, because it closes the owner's Botcito and replaces the installed version.
- [ ] 6.3 Write `docs/action-plugins.md` with a complete small example, and update `README.md` (how to build everything), `PRODUCT.md` and `docs/pet-recipes.md`. Verify: follow the document from zero with a new plugin, in a folder outside the repo, and it works.

## 7. Final check

- [ ] 7.1 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` and `openspec validate interaction-plugins --strict`. Verify: all pass with no warnings.
- [ ] 7.2 Write the list of manual checks for the owner: both modes on both monitors, each key combination of D9 including Win, and the focus of the app in front when the list opens.
