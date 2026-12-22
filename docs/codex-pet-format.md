# The codex-pet format

Botcito loads pets in the format used by OpenAI Codex "pets" (the ones produced by
the `hatch-pet` skill). This page records what that format is, what we confirmed
by inspecting the bundled pet (Otto), and how Botcito maps the format's states to
its own behaviour.

## Package layout

A pet is a folder with two files, plus one optional file that only Botcito reads:

```
otto/
├── pet.json
├── spritesheet.webp
└── personality.md     optional (Botcito only)
```

`pet.json`:

```json
{
  "id": "otto",
  "displayName": "Otto",
  "description": "Agente interno de IDEA: metódico, preciso y confiable.",
  "spriteVersionNumber": 2,
  "spritesheetPath": "spritesheet.webp"
}
```

| Field                 | Meaning                                                                           |
|-----------------------|-----------------------------------------------------------------------------------|
| `id`                  | Machine id (folder name in `~/.codex/pets/<id>`).                                |
| `displayName`         | Human name.                                                                       |
| `description`         | One-line description.                                                             |
| `spritesheetPath`     | Spritesheet path relative to the folder (usually `spritesheet.webp`).             |
| `spriteVersionNumber` | Optional. Missing or `1` = v1 atlas (9 rows); `2` = v2 atlas (11 rows, see below). Botcito reads it only as a hint: the image decides. |

Codex itself installs pets to `${CODEX_HOME:-~/.codex}/pets/<id>/`, so any folder
from there appears in Botcito's list, in **Options → Assistants**. Botcito calls
them *assistants*; the format keeps its name.

### As a zip

**Options → Assistants → Import zip...** installs a package from a `.zip` into the
assistants folder (`%USERPROFILE%\.codex\pets`, unless another one was chosen).
`pet.json` and the spritesheet can be at the root of the zip or inside a folder.
Before writing anything, Botcito checks that:

- there is exactly one `pet.json`, it is valid, and it has an `id`;
- `spritesheetPath` is a `.webp` or `.png` that is in the zip, next to `pet.json` or below;
- the picture is exactly 1536 × 1872 (v1) or 1536 × 2288 (v2), no standard row is
  empty, and in v2 the 16 look poses are drawn;
- the zip has up to 32 MB and 2000 entries, and the spritesheet up to 20 MB.

Only `pet.json`, the spritesheet and an optional `animations.json` are taken. If
the folder already has an assistant with that id, Botcito asks first, and moves
the old one to `.botcito-backups` inside the same folder.

### `personality.md` (optional, Botcito only)

Plain text (Markdown is fine) with the pet's default personality: how it is and
how it talks in Botcito's chat. Botcito uses it only as the starting text of
**Options → Assistants → Personality** while the user has not saved
a personality of their own; without the file, the `description` from `pet.json`
is used instead. Botcito never writes into the pet folder: the user's own text
is saved in `%APPDATA%\botcito\pets\<id>\PERSONALITY.md`.

The file does not change the format for Codex, which ignores files it does not
know, and a package without it loads in Botcito exactly as before. The bundled
Otto, Gesia and Vera ship one (`assets/pets/<id>/personality.md`). Importing a zip
leaves it out: that text goes to Claude, so it should not arrive unseen.

`id` also names the pet's data folder in Botcito (`%APPDATA%\botcito\pets\<id>`,
reduced to `[a-z0-9-]`; the folder name is used when `id` is missing), so two
packages with the same `id` share personality and memory.

## Spritesheet

- Transparent WebP (PNG also works in Botcito).
- **Grid of 192 × 208 px cells, 8 columns.**
- **v1: 1536 × 1872 px = 8 × 9 cells.** v2: 1536 × 2288 px = 8 × 11 cells.
- Cell `(col, row)` starts at `x = col × 192`, `y = row × 208` (zero based).
- Each row is one animation; frames run left to right, and unused cells at the
  end of a row are fully transparent.

### Rows (v1, shared by v2)

| Row | State           | Frames | Suggested timing (ms per frame)       | Meaning                                  |
|-----|-----------------|--------|----------------------------------------|------------------------------------------|
| 0   | `idle`          | 6      | 280, 110, 110, 140, 140, 320           | Calm idle loop (includes a blink)        |
| 1   | `running-right` | 8      | 120 each, last 220                     | Moving / dragged to the right            |
| 2   | `running-left`  | 8      | 120 each, last 220                     | Moving / dragged to the left             |
| 3   | `waving`        | 4      | 140 each, last 280                     | Greeting                                 |
| 4   | `jumping`       | 5      | 140 each, last 280                     | Excited jump                             |
| 5   | `failed`        | 8      | 140 each, last 240                     | Something went wrong (sad, slumps)       |
| 6   | `waiting`       | 6      | 150 each, last 260                     | Waiting for user input / approval        |
| 7   | `running`       | 6      | 120 each, last 220                     | Busy working on a task                   |
| 8   | `review`        | 6      | 150 each, last 280                     | Reviewing / focused                      |

### Look rows (v2)

v2 atlases add rows 9 and 10 with 16 "look direction" poses: row 9 columns 0-7
are 0°, 22.5°, ... 157.5°, and row 10 columns 0-7 are 180° ... 337.5°, clockwise
with 0° pointing up. All 16 cells are used and have no timing: each is a still
pose chosen by where the mouse is. When the pointer is on or near the pet (the
"deadzone"), the pet shows its normal idle frame.

Botcito loads the look poses when the spritesheet has at least 11 rows and all
16 look cells are drawn. A `pet.json` that says `2` with a 9-row image loads as
a v1 pet, and an 11-row image with a missing look cell also loads without look
poses: such pets never follow the mouse and behave as v1 pets.

There is **no dedicated sleep or blink row** in the format. The blink is part of
the idle loop.

## What we verified on the bundled pets

The bundled Otto, Gesia and Vera are v2 packages: `assets/pets/<id>/spritesheet.webp`
is 1536 × 2288 RGBA (8 × 11 cells) and `pet.json` says `"spriteVersionNumber": 2`.
Counting the non-empty leading cells of each row (any pixel with alpha > 0) gives,
for all three:

| Row | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|-----|---|---|---|---|---|---|---|---|---|---|----|
| Non-empty cells | **7** | 8 | 8 | 4 | 5 | 8 | 6 | 6 | 6 | 8 | 8 |

This matches the guide except the idle row, which has one extra frame (a small
glance in column 6). Botcito loads it and keeps the blink on columns 0-5 with the
guide's timings, so column 6 is unused. A unit test checks this layout
(`pet::tests::bundled_pets_match_the_codex_layout`). Visually:

- Row 0 (idle): eyes open → half closed → closed → half → open → open, plus a glance (Vera: open, open, closed, closed, open, open).
- Row 8 (review): Otto and Gesia hold a tablet on cols 0-2; Vera holds it only on cols 0-1, looks at you on cols 2-3 and smiles with closed eyes on cols 4-5.
- Rows 1/2: the pet leans and runs to the right / left.
- Row 5 (failed): sad, slumping.
- Row 6 (waiting): drawn as **falling asleep**: eyes open (col 0), drowsy (cols 1-2), eyes closed (cols 3-5). Vera already closes her eyes on col 2.
- Rows 9/10: the head turns towards each of the 16 directions; the pet stays on the same spot of the cell.

The earlier v1 sheets (1536 × 1872, rows 0-8 with 6 idle frames) are in git history.

Botcito does not rely on the fixed counts: it counts the non-empty leading cells
of each row at load time and clamps to what the pet provides.

## How Botcito uses the rows

The table below lists Botcito's **default** animation recipes. Any pet can
override them with an optional `animations.json` (in the pet folder, or in
`%APPDATA%\botcito\pets\<id>\` to tune a pet without touching its package);
see [pet-recipes.md](pet-recipes.md) for the schema, the action names and how
to change them from Options.

Every Botcito state that plays a guide row uses the guide's per-frame timings
exactly (pinned by `pet_view::tests::every_animation_uses_the_pinned_timings`).
Botcito's own uses of part of a row are not timed by the guide; they are marked
"Botcito timing" below.

| Botcito behaviour               | Row / frames used                                              |
|---------------------------------|----------------------------------------------------------------|
| Resting                         | Row 0, frame 0 held (Botcito timing)                           |
| Blink (random, around the configured average) | Row 0 columns 0-5 played once with the guide timings |
| Following the mouse (v2 pets, awake, no chat window, option on) | Rows 9/10, the pose closest to the pointer's direction, turning one 22.5° step at most every 50 ms; row 0 frame 0 when the pointer is on or near the pet. Starts after 0.6 s of mouse movement, stops after 2 s still. |
| Dragging to the right / left (no chat window open) | Row 1 / row 2; one frame per ~14 px dragged, capped by the max fps setting |
| Dragging the pet with the chat open | Nothing of its own: it moves the chat window, and the pet keeps what it is showing |
| Clicked while awake             | Row 3 (waving) played twice                                    |
| Falling asleep (v2 pets)        | Row 6 (waiting) columns 0-2 once, 500 ms each (Botcito timing) |
| Sleeping (v2 pets)              | Row 6 columns 3-5 looped, 1200/1200/1600 ms, one slow breath (Botcito timing), plus floating "z"s |
| Waking up on its own (v2 pets)  | Row 6 columns 2, 1, 0, 250 ms each (Botcito timing), then resting |
| Falling asleep (v1 pets)        | Row 5 frames 0-4, slowed down (Botcito timing)                 |
| Sleeping (v1 pets)              | Row 5 frames 4-5 (eyes closed) looped slowly, plus floating "z"s (Botcito timing) |
| Waking up on its own (v1 pets)  | Row 5 frames 4 → 0, slowed down (Botcito timing), then resting |
| Clicked while asleep (wake up)  | Row 4 (jumping) once, then back to resting                     |
| Slingshot: being pulled back    | Row 3 (waving) looped                                           |
| Slingshot: flying               | Row 1 / row 2 by horizontal direction, cycling faster with speed (capped by the max fps setting) |
| Slingshot: landed               | Row 5 frame 5 (knocked out), then row 4 to get up              |
| Catch me if you can, gas jets   | Row 4 (jumping) columns 1, 2, 3, 2 looped, 180/260/180/260 ms: the airborne frames, floating (Botcito timing) |
| Catch me if you can, fire or bubbles, slow | Row 3 (waving) looped                               |
| Catch me if you can, fire or bubbles, fast | Row 1 / row 2 by horizontal direction, cycling with speed |
| Walking back home               | Row 1 / row 2 looped with the guide timings (120 ms, last 220) |
| Chat: nothing going on, a card waiting for an answer, reply done | Row 0, resting with the normal blink |
| Chat: the user writing (input or card field) | Row 8 (review) columns 0, 1, 2, 1 looped, 150 ms each (taking notes). Bundled Otto: 1, 2. Bundled Gesia and Vera: 0, 1 |
| Chat: a pause while writing (0.7 s to 3 s after the last key) | The same loop goes on. Bundled Otto, Gesia and Vera: row 8 column 0 (attentive) |
| Chat: the user stopped writing (3 s after the last key) | Row 8 columns 3, 4, 5 once with the guide timings (150, 150, 280), then resting. Bundled Vera: columns 2, 3, 4, 5 (150, 150, 150, 280): she puts the tablet away, looks up and smiles |
| Chat: Claude thinking or writing | Row 7 (running) looped with the guide timings (120 ms, last 220) |
| Chat: something failed (turn error, process exit or crash, setup card) | Row 5 (failed) once with the guide timings (140 ms, last 240), then resting |

The pet wakes up on its own after **Options → Wake up on its own every**
(15 min by default, random ±25%, can be Off), and falls asleep again after
**Fall asleep after** without activity. Activity means clicking or dragging the
pet (including the slingshot and "Catch me if you can") and using the chat; moving the
mouse elsewhere does not count.

## Botcito-only files in a pet folder

Besides `pet.json` and the spritesheet, Botcito reads two optional files that
Codex ignores: `personality.md` (see above) and `animations.json` (see
[pet-recipes.md](pet-recipes.md)). Botcito never changes the files of a pet folder.

## Sources

- OpenAI `hatch-pet` skill: <https://github.com/openai/skills/blob/main/skills/.curated/hatch-pet/SKILL.md>
  (grid, row order, `pet.json` packaging; describes rows 1/2 as directional drag movement).
- Community guide, v1/v2 and per-frame timings: <https://codexpets.org/guides/codex-pet-spritesheet-format>
- Local inspection of `assets/pets/otto/spritesheet.webp` (see above).
