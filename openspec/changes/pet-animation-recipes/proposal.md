# Proposal

## Why

Every animation Botcito plays is hard-coded in Rust: which row, which frames, how long each frame shows and whether it loops. The tables live in `pet_view::seq`, `pet_view::sleep_timing`, a v1/v2 split for sleep, `Pet::waving_col`, and fixed frames in the slingshot and stalked modes. A pet whose sheet is drawn a little differently from Otto and Gesia (a waiting row that is not sleep, a review row with a different ending, a slower blink) can only be tuned by changing code. The owner wants each pet to carry its own animation "recipes", so any pet can be tuned by editing a file, without a new build.

While typing in the chat, the pet now loops the whole review row. Its last frames read as "finished, all OK" (a smile, a thumbs-up), so the loop looks wrong.

## What Changes

- **Animation recipes**: an optional Botcito-only file, `animations.json`, next to `pet.json` in the pet folder. For each Botcito action it says which row to use, which frames to play in order with a duration for each, and how they play: an `intro` played once, a `loop` repeated while the action lasts, and an `outro` played once when the action ends. A recipe can also `hold` its last frame. `pet.json`, the spritesheet and the codex-pet format are unchanged. Codex ignores the file.
- **Built-in defaults** reproduce today's behaviour exactly: the guide timings where the guide gives them, and Botcito's own timings elsewhere. The sleep default still depends on whether the pet has look poses (waiting row for v2 pets, failed row for v1 pets).
- **Layering**: the built-in defaults come first. A pet package's file overrides the actions it lists. A user file in the pet's data folder (`%APPDATA%\botcito\pets\<id>\animations.json`) overrides both, so the bundled Otto and Gesia can be tuned too.
- **Validation**: if the file is missing, unreadable or invalid JSON, the built-in defaults are used. A recipe that is unknown or bad, or that names a frame the sheet does not have, is dropped and the default for that action is used. Each problem is logged as a warning and shown in Options. Botcito never fails to load a pet because of a recipe file.
- **All actions covered**:
  - rest and blink;
  - drag right/left, walk right/left;
  - wave and the jump when woken up;
  - fall asleep, sleep and the auto-wake stir;
  - gaze (poses, deadzone face, turning step time);
  - chat idle, typing, attentive, running and failed;
  - slingshot aim, flight right/left and landed;
  - stalked annoyed and escape right/left.
- **Code**: the hard-coded tables are replaced by recipes. These are `pet_view::seq`/`seq_for`, `sleep_timing`, `Pet::waving_col`, the slingshot/stalked frame choices and the gaze step constant.
- **Bundled pets**: Otto and Gesia ship a `animations.json` that spells out their recipes, so it serves as a full example.
- **Typing fix (default recipe)**: while the user types, the pet loops the first review frames, where it holds the tablet and takes notes: cols 0, 1, 2, 1. When the 3 s hold after the last keystroke ends, it plays the rest of the review row once (cols 3, 4, 5) and then goes to idle. If the user types again during that ending, it goes back to the note-taking loop. Sending a message still switches to the running row at once.
- **Writing and attentive (added after the owner tried it)**: a new action, `chat_attentive`, plays when the user pauses for 0.7 s while writing. Without one, the pet's writing loop goes on. Changes between writing, attentive and the ending wait for the end of the current pass. The bundled pets get their own frames: Otto writes on cols 1, 2, Gesia on cols 0, 1, and both are attentive on col 0.
- **Reload pet**: an Options button reloads the current pet and its recipe files, so timings can be tuned without restarting. No file watching.
- `docs/pet-recipes.md` documents the schema with a full example. `docs/codex-pet-format.md` points to it.

## Capabilities

### New Capabilities
- `pet-animation-recipes`: the recipe file, its schema, layering, validation and fallback; the list of actions with their built-in defaults; the typing recipe with its ending; and reloading the pet.

### Modified Capabilities
<!-- None in openspec/specs/ (still empty). This change builds on the unarchived change `pet-gaze-autowake`. Its requirement "Review while the user types" (capability `chat-pet-states`) is refined here by the typing recipe: loop the note-taking frames, then play the ending once. -->

## Impact

- New `src/recipes.rs`: the schema types, the built-in defaults, loading and layering, validation against the sheet, and a small player that turns (recipe, start, now, ending) into a frame.
- `src/pet.rs`: `Pet` holds its resolved recipes and their warnings; `load_dir` and `bundled` read the package file and the user file.
- `src/pet_view.rs`, `src/chat/mod.rs`, `src/slingshot.rs`, `src/stalked.rs`, `src/gaze.rs` (step time): play recipes instead of the tables. The chat typing state gets the ending phase.
- `src/windows_ui/pet_section.rs` (or the pet row of Options): a "Reload pet" button and a recipe warnings line. `locales/en.json`, `locales/es.json`: their strings.
- `assets/pets/otto/animations.json`, `assets/pets/gesia/animations.json`, embedded like `personality.md`.
- `docs/pet-recipes.md` (new), `docs/codex-pet-format.md`.
- No new crates: `serde`/`serde_json` are already used.
