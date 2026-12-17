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
  "spritesheetPath": "spritesheet.webp"
}
```

| Field                 | Meaning                                                                           |
|-----------------------|-----------------------------------------------------------------------------------|
| `id`                  | Machine id (folder name in `~/.codex/pets/<id>`).                                |
| `displayName`         | Human name.                                                                       |
| `description`         | One-line description.                                                             |
| `spritesheetPath`     | Spritesheet path relative to the folder (usually `spritesheet.webp`).             |
| `spriteVersionNumber` | Optional. Missing or `1` = v1 atlas (9 rows); `2` = v2 atlas (11 rows, see below). |

Codex itself installs pets to `${CODEX_HOME:-~/.codex}/pets/<id>/`, so any folder
from there can be loaded in Botcito via **Options → Choose folder...**.

### `personality.md` (optional, Botcito only)

Plain text (Markdown is fine) with the pet's default personality: how it is and
how it talks in Botcito's chat. Botcito uses it only as the starting text of
**Options → Personality and memory → Personality** while the user has not saved
a personality of their own; without the file, the `description` from `pet.json`
is used instead. Botcito never writes into the pet folder: the user's own text
is saved in `%APPDATA%\botcito\pets\<id>\PERSONALITY.md`.

The file does not change the format for Codex, which ignores files it does not
know, and a package without it loads in Botcito exactly as before. The bundled
Otto and Gesia ship one (`assets/pets/<id>/personality.md`), embedded in the
binary like their `pet.json`.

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

v2 atlases add rows 9 and 10 with 16 "look direction" poses (0° to 337.5°
clockwise in 22.5° steps). Botcito currently only uses rows 0-8, so v1 and v2
pets both work.

There is **no dedicated sleep or blink row** in the format. The blink is part of
the idle loop.

## What we verified on the bundled Otto pet

`assets/pets/otto/spritesheet.webp` is 1536 × 1872 RGBA, i.e. the v1 layout.
Counting the non-empty cells of each row (any pixel with alpha > 0) gives:

| Row | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|-----|---|---|---|---|---|---|---|---|---|
| Non-empty cells | 6 | 8 | 8 | 4 | 5 | 8 | 6 | 6 | 6 |

which matches the table above exactly (this is also checked by a unit test,
`pet::tests::bundled_pets_match_the_codex_layout`). Visually:

- Row 0 (idle): eyes open → half closed → closed → half → open → glance. A blink.
- Rows 1/2: Otto leans and runs to the right / left.
- Row 5 (failed): sad eyes, then slumps with eyes closed (cols 4-6), then looks up.

Botcito does not rely on the fixed counts: it counts the non-empty leading cells
of each row at load time and clamps to what the pet provides.

## How Botcito uses the rows

| Botcito behaviour               | Row / frames used                                              |
|---------------------------------|----------------------------------------------------------------|
| Resting                         | Row 0, frame 0 held                                            |
| Blink (random, around the configured average) | Row 0 played once with the timings above                       |
| Dragging to the right / left    | Row 1 / row 2; one frame per ~14 px dragged, capped by the max fps setting |
| Clicked while awake             | Row 3 (waving) played twice                                    |
| Falling asleep                  | Row 5 frames 0-4, slowed down                                  |
| Sleeping                        | Row 5 frames 4-5 (eyes closed) looped slowly, plus floating "z"s |
| Clicked while asleep (wake up)  | Row 4 (jumping) once, then back to resting                     |
| Slingshot: being pulled back    | Row 3 (waving) looped                                           |
| Slingshot: flying               | Row 1 / row 2 by horizontal direction, cycling faster with speed (capped by the max fps setting) |
| Slingshot: landed               | Row 5 frame 5 (knocked out), then row 4 to get up              |
| Stalked: annoyed / slow         | Row 3 (waving) looped, plus a red "!" while annoyed            |
| Stalked: escaping fast          | Row 1 / row 2 by horizontal direction, cycling with speed      |
| Walking back home               | Row 1 / row 2 looped at 120 ms per frame                       |

Rows 6-8 (waiting, running, review) are loaded but not used yet.

## Sources

- OpenAI `hatch-pet` skill: <https://github.com/openai/skills/blob/main/skills/.curated/hatch-pet/SKILL.md>
  (grid, row order, `pet.json` packaging; describes rows 1/2 as directional drag movement).
- Community guide, v1/v2 and per-frame timings: <https://codexpets.org/guides/codex-pet-spritesheet-format>
- Local inspection of `assets/pets/otto/spritesheet.webp` (see above).
