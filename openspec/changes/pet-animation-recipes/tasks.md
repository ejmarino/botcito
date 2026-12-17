# Tasks

All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never touch the owner's running Botcito (`%TEMP%\botcito-preview`). Do not merge into main.

## 1. Recipe model

- [x] 1.1 Add `src/recipes.rs` with `Action`, `Recipe` (row, intro, loop, outro, hold), the gaze settings, and a pure `Player` (`frame(recipe, started, now, end_requested) -> ((row, col), finished)`, `frame_cycle(i)` for speed-driven actions). Verify with unit tests for intro-then-loop, one-shot end, hold, an outro after an end request, going back to the loop when asked to continue during the outro, and the cycle wrap.
- [x] 1.2 Built-in defaults for every action in design D5, including the v1/v2 choice for `fall_asleep`, `sleep` and `stir`. Verify with a pinned test that compares every default with the current tables (`seq`, `seq_for`, `sleep_timing`, `waving_col`, slingshot landed col 5, gaze 50 ms), before removing them.

## 2. Loading, layering and validation

- [x] 2.1 Parse `animations.json` (`serde_json::Value` first, then action by action). Validate rows, columns against the loaded sheet, the ms range, unknown fields and per-action allowed fields, and collect warnings. Verify with unit tests for each rejection reason in the "Safe fallback" requirement, and that one bad action does not hide the others.
- [x] 2.2 Layer the user data file over the package file over the defaults (design D2). `Pet` keeps the resolved recipes and the warnings. `load_dir` and `bundled` read both files, and the bundled pets embed theirs. Verify with tests using temp folders: no files; package only; user only; both; broken JSON; wrong version.

## 3. Play recipes everywhere

- [x] 3.1 Pet window and chat: replace `seq`/`seq_for`/`sleep_timing`/`frame_at_for` with recipe playback through `Anim` → `Action`. Verify: the pinned test from 1.2 still passes against the new playback, and `cargo test` is green.
- [x] 3.2 Drag, walk home, slingshot (aim, flight, landed), stalked (annoyed, escape) and gaze (step time, deadzone frame) read their recipes. Remove `Pet::waving_col` and `gaze::STEP_EVERY` as hard-coded values. Verify with unit tests for the frame choice of the speed-driven actions, and by running the app: drag, slingshot and stalked look as before.

## 4. Typing recipe

- [x] 4.1 `chat_typing` default: loop review 0, 1, 2, 1 at 150 ms; outro 3, 4, 5 at 150/150/280. The chat state asks typing to end when the 3 s hold runs out, plays the outro, then shows idle. Typing again during the outro goes back to the loop, and sending goes straight to running. Verify with unit tests of the chat state rules (typing, hold ended, outro playing, outro finished, typed again, sent) and by running the app: type, stop, see the ending once, then idle.

## 5. Bundled files, Options and docs

- [x] 5.1 Add `assets/pets/otto/animations.json` and `assets/pets/gesia/animations.json` (design D9 sample). Verify with a test that both load with no warnings and equal the v2 defaults.
- [x] 5.2 Options: a "Reload pet" button and a recipe warnings line under the pet row, with strings in `locales/en.json` and `locales/es.json`. Verify: the locale test passes, and running the app shows that editing the user file and pressing Reload changes the animation without a restart. Add a screenshot to `docs/screenshots/pets-v2/`.
- [x] 5.3 Write `docs/pet-recipes.md` (schema, actions table, layering, validation, a full example, how to tune with the user file and Reload) and link it from `docs/codex-pet-format.md`. Verify by reading it against the spec.

## 6. Final check

- [x] 6.1 `cargo fmt --check`, `cargo clippy --all-targets` with no warnings, `cargo test`, and `openspec validate pet-animation-recipes --strict`. Verify: all pass.
- [x] 6.2 Manual checks for the owner, with exact steps: copy a bundled recipe file into `%APPDATA%\botcito\pets\otto\`, slow the `sleep` loop, Reload, and see the slower breathing; break the JSON and see the Options warning with the defaults still in use; type in the chat and check the note-taking loop and the ending.

## 7. Manual checks for the owner

Use `E:\Orca-WorkTrees\botcito\pets-v2\target-worker\debug\botcito.exe`. To run it next to the preview Botcito, set `BOTCITO_ALLOW_SECOND_INSTANCE=1` and a separate `APPDATA` folder first. The user recipe file then goes under that folder: `<APPDATA>\botcito\pets\otto\animations.json`.

- [ ] 7.1 Typing loop and ending: open the chat with Otto and type a long sentence slowly. Expected: the pet holds its tablet and loops the note-taking frames (review cols 0, 1, 2, 1), never the thumbs-up. Stop typing. Expected: 3 s after the last key, it plays the ending once (smile, thumbs-up, done) and goes back to idle. Type again during the ending. Expected: back to the note-taking loop. Type and press Enter. Expected: the running row at once.
- [ ] 7.2 Reload pet: copy `assets/pets/otto/animations.json` to `<APPDATA>\botcito\pets\otto\animations.json` and change `blink` to `{ "row": "idle", "intro": [[0, 600], [2, 600], [0, 600]] }`, a slow blink. In Options, press **Reload pet** (Otto waves). Expected: the next blinks are the slow ones, with no restart. Delete the file and press Reload. Expected: the normal blink is back.
- [ ] 7.3 Broken recipe: in the same user file, set `sleep`'s loop to `[[3, 1200], [7, 1200]]` (column 7 is not drawn) and add `"dance": { "row": 0, "loop": [[0, 100]] }`. Reload. Expected: Options shows "Animation files: 2 problem(s); those recipes were skipped", with one line for each, and the pet still sleeps with the default breathing. Break the JSON (delete a brace) and Reload. Expected: one "not valid JSON" warning, and all defaults in use.
