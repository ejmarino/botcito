# Pet animation recipes (`animations.json`)

Every animation Botcito plays is a **recipe**: which row of the spritesheet it uses, which frames it shows in order, how long each one shows, and how they play (once, in a loop, held, with an ending). Botcito has built-in recipes for every action. A pet can override any of them with an optional `animations.json`, so a pet drawn differently from Otto and Gesia can be tuned without changing Botcito's code.

The file is Botcito-only. `pet.json`, the spritesheet and the codex-pet format (see [codex-pet-format.md](codex-pet-format.md)) do not change, and Codex ignores the file.

## Where the file goes

Botcito reads `animations.json` from two places, both optional:

1. **The pet folder**, next to `pet.json`. It ships with the pet. The bundled Otto and Gesia have one (`assets/pets/<id>/animations.json`), embedded in the binary.
2. **The pet's user data folder**: `%APPDATA%\botcito\pets\<id>\animations.json`, where `<id>` is the pet's `id` reduced to `[a-z0-9-]` (for example `otto`). Use this one to tune a pet, including the bundled ones, whose pet folder lives inside the binary.

For each action, the first **valid** recipe wins, in this order:

1. the user data folder's file;
2. the pet folder's file;
3. Botcito's built-in default.

A file overrides only the actions it lists. If a recipe in the user file is rejected, the pet folder's recipe for that action is used, and if that one is missing or rejected too, the default.

## Schema (version 1)

```json
{
  "version": 1,
  "actions": {
    "sleep": { "row": "waiting", "loop": [[3, 1200], [4, 1200], [5, 1600]] },
    "chat_typing": {
      "row": "review",
      "loop":  [[1, 150], [2, 150]],
      "outro": [[3, 150], [4, 150], [5, 280]]
    },
    "chat_attentive": { "row": "review", "loop": [[0, 150]] }
  }
}
```

- `version`: must be `1`.
- `actions`: one entry per action you want to change (names below).

A recipe has these fields:

| Field | Meaning |
|-------|---------|
| `row` | The spritesheet row: a number `0`-`10`, or a codex-pet state name: `idle`, `running-right`, `running-left`, `waving`, `jumping`, `failed`, `waiting`, `running`, `review`. |
| `intro` (or `frames`) | Frames played **once** when the action starts. |
| `loop` | Frames **repeated** for as long as the action lasts, after the intro. |
| `outro` | Frames played **once** when the action is asked to end, then it is finished. Only `chat_typing` has an end today. |
| `hold` | `true`: when a recipe has no loop, its last frame stays on screen until the action changes, instead of the action finishing. |

A frame is `[column, milliseconds]`: a column of the recipe's row, and how long it shows (16 to 60000 ms). Columns count from 0, left to right.

How a recipe plays:

- intro, then the loop, again and again;
- with no loop: the intro once, then the action finishes (or holds its last frame with `"hold": true`);
- when asked to end (typing): the outro once, from that moment.

**Speed-driven actions** (dragging, slingshot flight, escaping with fire or bubbles) advance one frame per distance or speed, not per time. They take only `row` and `loop`, and only the order of the frames counts. A frame may be a bare column (`[0, 1, 2, 3]`), or `[column, ms]` with the ms ignored.

**Gaze** (following the mouse with the v2 look poses) has its own shape:

```json
"gaze": { "step_ms": 50, "deadzone": ["idle", 0] }
```

- `step_ms`: time per 22.5° turning step, 16 to 1000 ms.
- `deadzone`: the `[row, column]` shown when the pointer is on or near the pet.

The 16 look poses themselves are rows 9-10 of the format and cannot be remapped.

## Actions and their defaults

"guide" means the codex-pet guide's timings. "v2 pets" are pets whose sheet has the 16 look poses; "v1 pets" do not.

| Action | Row | Default | Used for |
|--------|-----|---------|----------|
| `rest` | idle | loop `[0, 1000]` | standing still, in the pet window and the chat |
| `blink` | idle | intro 0-5: 280, 110, 110, 140, 140, 320 (guide) | the random blink |
| `wave` | waving | intro 0-3 twice: 140, 140, 140, 280 (guide) | double-click while awake, a new pet chosen |
| `wake` | jumping | intro 0-4: 140 ×4, 280 (guide) | clicked while asleep, getting up after a slingshot landing |
| `fall_asleep` | v2: waiting, v1: failed | v2: intro 0, 1, 2, 500 each. v1: intro 0-4: 260, 260, 300, 360, 500 | falling asleep |
| `sleep` | v2: waiting, v1: failed | v2: loop 3, 4, 5: 1200, 1200, 1600. v1: loop 4, 5: 1200 each | asleep, with the floating "z"s |
| `stir` | v2: waiting, v1: failed | v2: intro 2, 1, 0, 250 each. v1: intro 4-0: 500, 360, 300, 260, 260 | waking up on its own |
| `drag_right`, `drag_left` | running-right, running-left | loop 0-7 (speed-driven) | being dragged with no chat window open (with the chat open, the pet keeps what it is showing) |
| `walk_right`, `walk_left` | running-right, running-left | loop 0-7: 120 ×7, 220 (guide) | walking back home after a slingshot |
| `gaze` | rows 9-10 | `step_ms` 50, `deadzone` `["idle", 0]` | following the mouse (v2 pets) |
| `chat_typing` | review | loop 0, 1, 2, 1: 150 each; outro 3, 4, 5: 150, 150, 280 (guide) | the user writing in the chat; the outro plays once when they stop (3 s after the last key) |
| `chat_attentive` | as `chat_typing` | the pet's own `chat_typing`, without its outro | the user paused while writing (0.7 s to 3 s after the last key) |
| `chat_running` | running | loop 0-5: 120 ×5, 220 (guide) | Claude thinking or writing |
| `chat_failed` | failed | intro 0-7: 140 ×7, 240 (guide) | a turn error, a crash, a setup card |
| `slingshot_aim` | waving | loop 0-3: 140, 140, 140, 280 (guide) | being pulled back |
| `slingshot_flight_right`, `slingshot_flight_left` | running-right, running-left | loop 0-7 (speed-driven) | flying |
| `slingshot_landed` | failed | intro `[5, 700]`, hold | knocked out after landing |
| `stalked_annoyed` | waving | loop 0-3: 140, 140, 140, 280 (guide) | "Catch me if you can" with fire or bubbles: escaping slowly |
| `stalked_escape_right`, `stalked_escape_left` | running-right, running-left | loop 0-7 (speed-driven) | "Catch me if you can" with fire or bubbles: escaping fast |
| `stalked_thrusters` | jumping | loop 1, 2, 3, 2: 180, 260, 180, 260 | "Catch me if you can" with the gas jets: floating, the whole time |

The chat's idle state uses `rest` and `blink`. With the default recipes, the slingshot flight and the `stalked_*` escapes and thrusters cycle only through the cells the sheet has drawn in that row.

### Writing in the chat

While the user writes, the pet goes through three stages:

1. **Writing down** (`chat_typing`): keys are being pressed.
2. **Attentive** (`chat_attentive`): no key for 0.7 s. The pet waits, ready to go on.
3. **The ending** (the `outro` of `chat_typing`): no key for 3 s. It plays once, then the pet rests. It is the same whether the pet was writing or attentive.

A running sequence is never cut. The current pass of the loop plays to its end (or the intro, if that is what is playing), and then the next stage starts. If the user goes back to the previous stage before that, the loop just goes on. So long passes make the pet react later: keep them short. Two things do not wait: writing again during the ending, and sending the message.

A pet that does not define `chat_attentive` uses the same sequence as its `chat_typing`, whichever file that one comes from, so the loop goes on through the pause without starting over. A `chat_attentive` that is rejected in every file counts as not defined. If the pet folder defines `chat_attentive` and your user file changes only `chat_typing`, the pet folder's attentive recipe still applies.

The bundled pets define both, on the review row: Otto writes on columns 1, 2 and Gesia on columns 0, 1; both are attentive on column 0.

## What is checked

Botcito never fails to load a pet because of `animations.json`.

- A missing file is skipped without a word.
- A file that cannot be read, is not valid JSON, or does not have `"version": 1` is skipped whole, with one warning.
- A single recipe is skipped, with a warning, and the next source is used for that action, when:
  - the action name is unknown;
  - it has a field the action does not support (for example `outro` on anything but `chat_typing`, or `intro` on a speed-driven action);
  - a field has the wrong type;
  - the row is unknown, or has no drawn frames in this spritesheet;
  - a frame names a column the sheet has not drawn in that row;
  - a duration is outside 16-60000 ms (`step_ms`: 16-1000);
  - it has no frames.

One bad recipe never hides the others in the same file. The warnings are listed in **Options**, under the pet, and written to the log.

## Tuning a pet

1. Copy the pet's file to its user data folder, for example `assets/pets/otto/animations.json` to `%APPDATA%\botcito\pets\otto\animations.json`. You can also start from an empty file with only the actions you want to change.
2. Edit the timings or frames.
3. In **Options**, press **Reload pet**. Botcito reloads the pet and its recipe files, and the new recipes apply at once, without a restart.
4. If Options lists a problem, fix it and reload. To go back, delete the user file and reload.

## Full example

The bundled Otto's `animations.json`. It spells out every action, so it is a good starting point. All of them have the default values except `chat_typing` and `chat_attentive`, which are Otto's own (Gesia's file differs only in `chat_typing`, with columns 0 and 1):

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
    "stalked_escape_left":  { "row": "running-left",  "loop": [0, 1, 2, 3, 4, 5, 6, 7] },
    "stalked_thrusters":    { "row": "jumping", "loop": [[1, 180], [2, 260], [3, 180], [2, 260]] }
  }
}
```

A smaller example: a pet whose waiting row is a real "waiting" animation, not sleep, can sleep on its idle frames instead:

```json
{
  "version": 1,
  "actions": {
    "fall_asleep": { "row": "idle", "intro": [[0, 400], [3, 600]] },
    "sleep":       { "row": "idle", "loop": [[2, 2000], [3, 2000]] },
    "stir":        { "row": "idle", "intro": [[3, 300], [0, 300]] }
  }
}
```
