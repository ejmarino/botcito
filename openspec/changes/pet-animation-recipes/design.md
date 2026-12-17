# Design

## Context

See `proposal.md` for the motivation. What the code does today (branch `pets-v2`, after `pet-gaze-autowake`):

- `pet_view::seq(Anim)` maps each `Anim` to `(row, [(col, ms)], looping)`. `seq_for` swaps fall asleep, sleep and stir to the waiting row for pets with look poses, using `pet_view::sleep_timing`. `frame_at_for` turns `(anim, start, now)` into a frame and a "finished" flag. The pet window and the chat both use it.
- Some actions are not timed: drag frames advance with the distance dragged (capped by "Max animation speed when dragging"), and slingshot flight and stalked escape advance with speed. Each of these only picks the next column, modulo the row length.
- Fixed frames: the slingshot aim and stalked "annoyed" use `Pet::waving_col` (140/280 ms), and the slingshot landing shows failed col 5. The gaze turns one pose every `gaze::STEP_EVERY` (50 ms), and its deadzone shows idle col 0.
- The chat picks `Rest`/`Blink`, `Review` (typing, looping the whole row), `Working` and `Failed` with `chat_anim`.
- `Pet::load_dir` reads `pet.json`, the spritesheet and the optional `personality.md`. The bundled pets embed the same files with `include_*!`. Per-pet user data lives in `%APPDATA%\botcito\pets\<id>\` (`pet_data`).

## Goals / Non-Goals

**Goals:**
- One data model for every animation, with defaults equal to today's tables. A pinned test proves this, so the refactor alone changes nothing on screen apart from the typing fix.
- Any pet can override any action from a file, safely: a bad file never breaks loading or animation.
- The owner can tune the bundled pets without rebuilding, and see a change without restarting.

**Non-Goals:**
- Changing the codex-pet format or `pet.json`.
- New actions or new behaviour beyond the typing ending. For example, it does not add new triggers or let one recipe use several rows.
- A visual recipe editor, or watching files for changes.
- Recipes for the physics of the slingshot and stalked modes (speeds, durations). Only their frames are recipes.

## Decisions

### D1. File name and location
`animations.json`, optional, in two places:

1. **The pet package**, next to `pet.json`. It ships with the pet. The bundled Otto and Gesia embed theirs.
2. **The pet's user data folder**: `%APPDATA%\botcito\pets\<id>\animations.json`. This is where the owner tunes a pet, including the bundled ones, whose package lives inside the binary.

The owner chose the plain name `animations.json`. It follows the `personality.md` precedent: optional, read-only, and ignored by Codex. If the codex-pet format ever defines its own `animations.json`, Botcito will need to tell the two apart (for example by its `"version"` and `"actions"` keys); that risk is accepted.

*Alternatives*: `animations.json` (proposed first, to rule out a clash with the format) was not chosen. A `"botcito"` key inside `pet.json` was rejected because it changes `pet.json`, and Botcito never writes into the pet folder.

### D2. Layering
For each action, the first source that has a **valid** recipe for it wins:

1. the user data file;
2. the package file;
3. the built-in default (for sleep, chosen by whether the pet has look poses).

A file overrides only the actions it lists. An invalid recipe in the user file falls through to the package recipe, then to the default. Unknown action names are reported and ignored, so a file written for a newer Botcito still loads.

### D3. Schema (version 1)

```json
{
  "version": 1,
  "actions": {
    "<action>": {
      "row": "waiting",
      "intro": [[0, 500], [1, 500], [2, 500]],
      "loop":  [[3, 1200], [4, 1200], [5, 1600]],
      "outro": [[2, 250], [1, 250], [0, 250]],
      "hold": false
    }
  }
}
```

- `version`: must be 1. A file with another version is ignored as a whole, with a warning.
- `row`: a row number (0-10), or one of the guide's state names: `idle`, `running-right`, `running-left`, `waving`, `jumping`, `failed`, `waiting`, `running`, `review`.
- A frame is `[col, ms]`: a column of that row and how long it shows. `ms` must be 16 to 60000.
- `intro`: played once when the action starts.
- `loop`: repeated for as long as the action lasts. With no loop, the action is a one-shot. It ends after the intro (and outro), unless `hold` is true, in which case the last frame stays until the action changes.
- `outro`: played once when the action is asked to end (today only typing uses this), then the action is finished. If the action is asked to continue during the outro (the user types again), it goes back to the loop.
- `frames` is shorthand for `intro`.
- At least one of `intro`/`frames`/`loop` must be present.

**Speed-driven actions** (`drag_*`, `slingshot_flight_*`, `stalked_escape_*`): only the order of the frames is used. A frame may be written as a bare column (`[0, 1, 2]`) or as `[col, ms]` with the `ms` ignored. They take only `row` and `loop`.

**Gaze** has its own small shape:

```json
"gaze": { "step_ms": 50, "deadzone": ["idle", 0] }
```

`step_ms` is the time per 22.5° turning step (16 to 1000). `deadzone` is the `[row, col]` shown when the pointer is on or near the pet. The 16 poses themselves are fixed by the format (rows 9-10) and are not a recipe.

### D4. Validation
A recipe is rejected, and that action falls back as in D2, when:

- it has an unknown field, or the wrong type for a field;
- its row is not a number 0-10 or a known name;
- a frame's column is not one of that row's drawn cells (the loader's non-empty leading cells), or the row has no cells;
- an `ms` is out of range;
- it has no frames, or it uses a field its action does not support (for example `outro` on a speed-driven action).

Each rejection is a warning with the source file, the action and the reason, for example: `animations.json: "sleep": column 6 of row "waiting" is not drawn (the row has 6 frames: 0-5)`. Warnings go to the log (`eprintln!`, as other load notes do) and are kept on the `Pet`, so Options can show them (D8).

If the file is missing, it is silently skipped. If it is unreadable, is not JSON or has the wrong version, there is one warning and the whole file is skipped. Parsing uses `serde_json::Value` first, then each action on its own, so one bad action never hides the others.

### D5. Actions and their defaults
These defaults reproduce today's behaviour; a pinned test checks them against the old tables. "guide" means the codex-pet guide's timings.

| Action | Row | Default | Used for |
|--------|-----|---------|----------|
| `rest` | idle | loop `[0, 1000]` | standing still (pet window and chat) |
| `blink` | idle | intro 0-5: 280, 110, 110, 140, 140, 320 (guide) | random blink (pet window and chat) |
| `wave` | waving | intro 0-3 twice: 140, 140, 140, 280 (guide) | double-click while awake, new pet chosen |
| `wake` | jumping | intro 0-4: 140 ×4, 280 (guide) | clicked while asleep, getting up after a slingshot landing |
| `fall_asleep` | v2: waiting / v1: failed | v2: intro 0-2, 500 each. v1: intro 0-4: 260, 260, 300, 360, 500 | falling asleep |
| `sleep` | v2: waiting / v1: failed | v2: loop 3, 4, 5: 1200, 1200, 1600. v1: loop 4, 5: 1200, 1200 | asleep, with the "z"s |
| `stir` | v2: waiting / v1: failed | v2: intro 2, 1, 0, 250 each. v1: intro 4-0: 500, 360, 300, 260, 260 | waking up on its own |
| `drag_right` / `drag_left` | running-right / running-left | loop 0-7 (speed-driven) | being dragged with no chat window open |
| `walk_right` / `walk_left` | running-right / running-left | loop 0-7: 120 ×7, 220 (guide) | walking back home |
| `gaze` | rows 9-10 | `step_ms` 50, deadzone `["idle", 0]` | following the mouse |
| `chat_typing` | review | loop 0, 1, 2, 1, 150 each; outro 3, 4, 5: 150, 150, 280 (guide) | the user writing in the chat (new, D6) |
| `chat_attentive` | as `chat_typing` | the pet's effective `chat_typing`, without its outro | a pause while writing (new, D6) |
| `chat_running` | running | loop 0-5: 120 ×5, 220 (guide) | Claude thinking or writing |
| `chat_failed` | failed | intro 0-7: 140 ×7, 240 (guide) | a turn error, a crash, a setup card |
| `slingshot_aim` | waving | loop 0-3: 140, 140, 140, 280 (guide) | being pulled back |
| `slingshot_flight_right` / `_left` | running-right / running-left | loop 0-7 (speed-driven) | flying |
| `slingshot_landed` | failed | intro `[5, 700]`, hold | knocked out after landing |
| `stalked_annoyed` | waving | loop 0-3: 140, 140, 140, 280 (guide) | annoyed or escaping slowly |
| `stalked_escape_right` / `_left` | running-right / running-left | loop 0-7 (speed-driven) | escaping fast |

The chat's idle state uses `rest` and `blink`. Dragging the pet in the open chat plays no action of its own (owner decision, see D13 in `pet-gaze-autowake`). Its double-click uses `wave`. With the default recipes, slingshot flight and stalked escape cycle only through the cells the sheet has drawn in that row (as `% count` did before); dragging keeps the 8-frame order and the renderer clamps, as before.

### D6. Typing recipe (the fix)
The review row of the v2 art (row 8) shows, for both pets:

- cols 0-2: holding a tablet and reading or writing on it. Otto looks at it; Gesia looks at it and closes her eyes on col 2.
- col 3: a smile (Otto, still with the tablet) or a thumbs-up (Gesia).
- col 4: a thumbs-up (Otto) or hands on hips (Gesia).
- col 5: done (Otto puts the tablet away; Gesia claps).

The **built-in** writing loop, for pets without a file, is cols 0, 1, 2, 1 at 150 ms each: a ping-pong that does not jump from col 2 back to col 0, with the guide's per-frame time. The ending is cols 3, 4, 5 at 150, 150, 280 ms (the guide's timings for those frames). Then the pet goes to idle.

**Two states while writing (owner decision after trying the build).** `chat_typing` is the pet writing down while keys are pressed. The new `chat_attentive` is the pet waiting during a pause. The bundled pets' frames, which the owner counted from 1:

| Pet | Attentive | Writing down |
|-----|-----------|--------------|
| Otto | col 0: faces the viewer, tablet in hand | cols 1, 2: head turned down to the tablet |
| Gesia | col 0: faces the viewer, tablet in hand | cols 0, 1: the same, then head tilted in concentration |

Every frame lasts 150 ms, the guide's time for the review row. A pass is then 300 ms writing and 150 ms attentive, so the pet reacts quickly even though it never cuts a pass. Gesia's col 2 (eyes closed) is no longer used while writing.

**Fallback.** `chat_attentive` has no sequence of its own by default. After layering, if no file gave a valid one, it copies the effective `chat_typing` without the outro. It accepts no `outro`: the ending always comes from `chat_typing`. When both sequences are the same, the loop goes on through the change without starting over, so an intro is not repeated.

**Timing.** The phase depends on the time since the last key:

- under `TYPING_ATTENTIVE_AFTER` (0.7 s): writing down. Normal gaps between keys are about 0.1-0.4 s, so the pet does not flicker between states, and 0.7 s leaves over 2 s of attentive before the ending;
- under `TYPING_REVIEW_HOLD` (3 s): attentive;
- from there on: the ending.

**No interruptions.** `chat::typing::TypingAnim` is a pure state machine driven by the chat's tick. It changes phase only at the end of a pass (`Recipe::last_pass_end`: the intro's end, or a whole turn of the loop), also when going to the ending. If the wanted phase changes back before that, nothing happens and the loop goes on. The next sequence starts counting from the exact end of the pass, not from the tick. The chat draws the time of the last tick, so it never shows the first frame of a pass that the next tick replaces.

Two changes do not wait: writing again during the ending goes back to writing at once (as before), and sending a message shows `chat_running` at once (as before).

Otherwise `chat_anim` is as before: the writing states win over the rest until the ending has played, then `chat_running` if Claude is working with no card open, else idle.

### D7. Playing recipes
`recipes::Player` is a pure function of `(recipe, started_at, now, end_requested_at)`. It returns `(row, col)` and whether it has finished. `Anim` stays as the state machine's enum. `seq`/`seq_for` are replaced by `pet.recipes.get(Action)`, mapping each `Anim` to an `Action` (the chat's `Review` maps to `chat_typing`, and `Working` to `chat_running`). Speed-driven callers keep their counters and ask the recipe for `frame_cycle(i)` (the i-th frame of the loop, modulo its length). The slingshot and stalked modes ask for their actions, and the gaze reads `step_ms` and the deadzone frame from the pet. All of this is unit-testable without gpui.

### D8. Options: warnings and "Reload pet"
- Under the pet row in Options, a muted line when the pet's recipe files had problems: "Animation file: 2 problems (first: …)" / "Archivo de animaciones: 2 problemas (el primero: …)". The problem text itself is technical and stays in English, like other load errors.
- A **Reload pet** / **Recargar mascota** button next to "Choose folder...". It re-runs the current pet's load (`set_pet_dir` or `set_bundled_pet` with the current config), which re-reads `pet.json`, the sheet and both recipe files, and applies the result like choosing the pet again. This is a few lines, because the load and switch paths already exist.
- File watching is not added. It would need a new crate (`notify`) and debouncing, and a button is enough for tuning.

### D9. Bundled pets
`assets/pets/otto/animations.json` and `assets/pets/gesia/animations.json` list every action, so they double as full examples. They have the default values except for `chat_typing` and `chat_attentive` (D6). They are embedded with `include_str!` like `personality.md`. A test loads both and checks that they produce no warnings and equal the built-in v2 defaults, apart from those two actions, which have their own test.

#### Sample: `assets/pets/otto/animations.json`

```json
{
  "version": 1,
  "actions": {
    "rest":        { "row": "idle", "loop": [[0, 1000]] },
    "blink":       { "row": "idle", "intro": [[0, 280], [1, 110], [2, 110], [3, 140], [4, 140], [5, 320]] },
    "wave":        { "row": "waving", "intro": [[0, 140], [1, 140], [2, 140], [3, 280], [0, 140], [1, 140], [2, 140], [3, 280]] },
    "wake":        { "row": "jumping", "intro": [[0, 140], [1, 140], [2, 140], [3, 140], [4, 280]] },

    "fall_asleep": { "row": "waiting", "intro": [[0, 500], [1, 500], [2, 500]] },
    "sleep":       { "row": "waiting", "loop": [[3, 1200], [4, 1200], [5, 1600]] },
    "stir":        { "row": "waiting", "intro": [[2, 250], [1, 250], [0, 250]] },

    "drag_right":  { "row": "running-right", "loop": [0, 1, 2, 3, 4, 5, 6, 7] },
    "drag_left":   { "row": "running-left",  "loop": [0, 1, 2, 3, 4, 5, 6, 7] },
    "walk_right":  { "row": "running-right", "loop": [[0, 120], [1, 120], [2, 120], [3, 120], [4, 120], [5, 120], [6, 120], [7, 220]] },
    "walk_left":   { "row": "running-left",  "loop": [[0, 120], [1, 120], [2, 120], [3, 120], [4, 120], [5, 120], [6, 120], [7, 220]] },

    "gaze":        { "step_ms": 50, "deadzone": ["idle", 0] },

    "chat_typing":    { "row": "review", "loop": [[1, 150], [2, 150]], "outro": [[3, 150], [4, 150], [5, 280]] },
    "chat_attentive": { "row": "review", "loop": [[0, 150]] },
    "chat_running":   { "row": "running", "loop": [[0, 120], [1, 120], [2, 120], [3, 120], [4, 120], [5, 220]] },
    "chat_failed":    { "row": "failed", "intro": [[0, 140], [1, 140], [2, 140], [3, 140], [4, 140], [5, 140], [6, 140], [7, 240]] },

    "slingshot_aim":          { "row": "waving", "loop": [[0, 140], [1, 140], [2, 140], [3, 280]] },
    "slingshot_flight_right": { "row": "running-right", "loop": [0, 1, 2, 3, 4, 5, 6, 7] },
    "slingshot_flight_left":  { "row": "running-left",  "loop": [0, 1, 2, 3, 4, 5, 6, 7] },
    "slingshot_landed":       { "row": "failed", "intro": [[5, 700]], "hold": true },

    "stalked_annoyed":      { "row": "waving", "loop": [[0, 140], [1, 140], [2, 140], [3, 280]] },
    "stalked_escape_right": { "row": "running-right", "loop": [0, 1, 2, 3, 4, 5, 6, 7] },
    "stalked_escape_left":  { "row": "running-left",  "loop": [0, 1, 2, 3, 4, 5, 6, 7] }
  }
}
```

Gesia's file differs only in `chat_typing`, which loops columns 0 and 1.

## Risks / Trade-offs

- [The refactor touches every animation path] → A pinned test compares every default recipe with today's tables before the old code is removed, and the manual checks of `pet-gaze-autowake` still apply.
- [A user file with a typo silently changes nothing] → Every rejected recipe is warned about in Options, with its reason.
- [Recipes can make a pet look broken (for example, a 16 ms loop)] → The ms range is limited, and Reload or deleting the user file restores the package recipe or the default.
- [Two files to look at when tuning] → Options' warning line names the file. The docs explain the order.
- [Old Botcito versions ignore the file] → They are unaffected: the file is optional and extra.

## Migration Plan

Nothing to migrate: the file is new and optional. A pet without it behaves exactly as before. Rollback means reverting the branch.

## Decided by the owner

- File name: `animations.json`.
- The user data copy in `%APPDATA%\botcito\pets\<id>\` is kept.
- Recipe warnings are shown in Options.
- The built-in typing loop is the ping-pong 0, 1, 2, 1. After trying it, the owner asked for two states while writing (writing down and attentive), changes only at the end of a pass, and each bundled pet's own frames (D6).
