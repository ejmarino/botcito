# Explore: codex-pet v2, gaze that follows the mouse, and waking on its own

Status: exploration only (OpenSpec explore). No app code was changed.
Date: 2026-12-17. Branch: `pets-v2` (from `main`, after the chat window and per-pet personality and memory).
Sources:

- Community guide <https://codexpets.org/guides/codex-pet-spritesheet-format> (checked 2026-11-05 by its authors) and its linked verification notes <https://codexpets.org/references/pet-format-and-session-checks-2026-11-05.txt>.
- The owner's v2 packages in `Downloads\otto-codex-pet` and `Downloads\gesia-codex-pet`, read as image data only (pixel counts per cell and a contact sheet of rows 0, 9 and 10, made by a throwaway program outside the repo).
- Botcito's code on this branch: `src/pet.rs`, `src/pet_view.rs`, `src/chat/mod.rs`, `src/config.rs`, `src/windows_ui.rs`, `src/platform.rs`, `docs/codex-pet-format.md`.

## 1. What the format guide says about v2

| | v1 | v2 |
|---|---|---|
| Grid | 8 × 9 cells | 8 × 11 cells |
| Image | 1536 × 1872 px | 1536 × 2288 px |
| Cell | 192 × 208 px | 192 × 208 px |
| `pet.json` | `spriteVersionNumber` absent or `1` | `"spriteVersionNumber": 2` |

- Rows 0-8 are the same in both versions (idle, running-right, running-left, waving, jumping, failed, waiting, running, review), with the same frame counts and timings.
- **Row 9** holds 8 look poses at 0°, 22.5°, ... 157.5°. **Row 10** holds 8 more at 180° ... 337.5°. That is 16 directions in 22.5° steps, **clockwise, with 0° pointing up** (twelve o'clock). All 16 cells are used.
- The look rows have no timing: each cell is a still pose, chosen by pointer direction.
- "The pointer deadzone uses the idle pose": when the pointer is too close to the pet to give a direction, the pet shows its normal idle frame.
- A v2 pet must be authored as v2; stretching a v1 image or only changing the JSON field is not a v2 pet. Keep existing packages in their original version.
- Unused cells must be fully transparent. The verification notes say some legacy packages carry non-zero RGB in fully transparent pixels.
- The guide says browser previews do not show the look sequence, and v2 support is not established in every desktop client. There is no published rule for how fast to turn, how far the deadzone is, or when to stop looking.

## 2. What the owner's v2 packages contain

Both `pet.json` files are the current bundled ones plus `"spriteVersionNumber": 2`. Nothing else changed in the JSON.

Both spritesheets are 1536 × 2288 (11 rows). Non-empty cells per row (any pixel with alpha > 0):

| Row | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|-----|---|---|---|---|---|---|---|---|---|---|----|
| Otto v2 | **7** | 8 | 8 | 4 | 5 | 8 | 6 | 6 | 6 | 8 | 8 |
| Gesia v2 | **7** | 8 | 8 | 4 | 5 | 8 | 6 | 6 | 6 | 8 | 8 |
| Guide | 6 | 8 | 8 | 4 | 5 | 8 | 6 | 6 | 6 | 8 | 8 |

Findings:

- **The whole sheet was redrawn**, not just extended: pixel counts differ in every cell compared with the bundled v1 sheets, and transparent pixels are clean (the bundled v1 sheets have the "dirty transparent RGB" the guide warns about; the v2 ones do not).
- **The idle row has 7 frames, one more than the guide.** Column 6 is another open-eyed frame (a small glance). Botcito counts leading non-empty cells, so it loads; the blink sequence uses columns 0-5 and would ignore column 6. The unit test `bundled_pets_match_the_codex_layout` expects 6 and would fail.
- **The look poses match the guide's layout**: row 9 col 0 looks up, row 9 col 4 looks to its right (screen right), row 10 col 0 looks down (at the viewer's feet), row 10 col 4 looks to screen left. The head (and partly the body) turns, not only the eyes, while the pet stays in the same spot of the cell, so swapping poses does not make it jump around.
- **Files are larger**: 2.19 MB (Otto) and 2.06 MB (Gesia), against 0.62 MB and 0.61 MB today. Both are embedded with `include_bytes!`, so the binary grows by about 3 MB.

## 3. The gap with today's code

| Area | Today | Needed |
|------|-------|--------|
| `Manifest` (`src/pet.rs`) | No `spriteVersionNumber` field (ignored by serde) | Read it as a hint |
| Size check | Needs ≥ 9 rows, any multiple of the cell | Already accepts 11 rows |
| Rows loaded | `0..MIN_ROWS` (rows 0-8 only) | Rows 9-10 when present and complete |
| Look frames | None | 16 poses with shadow and hit-region runs, like other frames |
| Animation (`Anim`, `seq`) | Sequences of `(col, ms)` on one row | A held pose chosen per tick (not a timed sequence) |
| Cursor | `platform::cursor_pos()` (`GetCursorPos`) already used during drags, slingshot, stalked | Also sampled while awake and idle |
| Ticker | Pet window ticks every 33 ms (8 ms while dragging), always, even asleep | Reused; no new thread or timer |
| Sleep | `last_interaction` + `sleep_after_secs`; only a click/chat open wakes it | A timer that wakes it on its own |
| Options | Sleep after, blink every, idle mode... | Auto-wake interval (and an on/off for the gaze) |
| Docs and test | v1 only; bundled test expects 6 idle frames | v2 rows, the 7-frame idle row |

Memory and load time: each frame keeps an image and a blurred shadow (about 320 KB of BGRA per frame). The 16 poses add about 5 MB of RAM and about a quarter more load time (the shadow blur dominates). Acceptable for a desktop pet; noted so it is not a surprise.

## 4. Options and recommendations

### 4.1 Loading v2

- **A. Trust the image.** Load rows 9-10 whenever the sheet has 11 rows and all 16 look cells are non-empty; treat `spriteVersionNumber` as information only. A `pet.json` that says 2 with a 9-row image loads as v1 (no gaze), with a log line, not an error.
- **B. Trust the JSON.** Load look rows only when `spriteVersionNumber == 2`; error if the image is short.

**Recommendation: A.** It matches how Botcito already handles rows (counts what is there, clamps, never refuses a pet that has a usable idle row) and keeps every old pet loading. A pet with incomplete look rows gets no gaze rather than a broken one.

The extra idle frame: keep the blink on columns 0-5 with the guide's timings (column 6 unused) and change the test to "at least the guide's counts". Open question below if the owner wants column 6 used.

### 4.2 Bundled Otto and Gesia

Copy `pet.json` and `spritesheet.webp` from the two packages into `assets/pets/<id>/`, keeping `personality.md`. Botcito never runs anything from them; they are data embedded with `include_bytes!` as today. The decision is only whether to accept the ~3 MB larger binary (recommended: yes, the art is lossless and the installer is still small) or re-encode lossy.

### 4.3 Gaze: when it starts and stops

The owner's rule: the mouse moving for more than 0.6 s starts the gaze; it keeps following until the mouse has been still for 2 s; only while awake.

Proposed tracker (pure logic, unit-tested, shared by the pet window and the chat window):

- Sample the cursor every tick (33 ms). A sample "moves" when the cursor travelled ≥ 3 physical px since the previous sample (ignores jitter).
- A **movement streak** starts at the first moving sample and survives gaps of up to 150 ms (a 33 ms tick can see no change in the middle of a slow move). When the streak reaches **0.6 s**, gazing starts.
- While gazing, every moving sample refreshes "last moved". When the mouse has been still for **2 s**, gazing stops and the pet eases back to rest.
- The tracker is reset (and sampling stops) whenever the pet is asleep, falling asleep, dragged, in the slingshot or stalked overlay, or walking home. After it wakes, following only comes back after a new 0.6 s of movement.

### 4.4 Gaze: which pose

- Eye point: the centre of the pet's body box (`Pet::body`, from the first idle frame) moved to its upper third, converted to screen pixels with the window rect and current scale.
- Angle = `atan2(dx, -dy)` in degrees, 0 = up, clockwise; pose index = `round(angle / 22.5) mod 16`; index 0-7 is row 9 column index, 8-15 is row 10 column index − 8.
- **Deadzone**: when the cursor is within the pet's own window rect (or closer than half the window height to the eye point), show the idle pose, as the guide says. This also means the pet looks "at you" while you are about to click it.
- **Hysteresis**: change to a new pose only when the angle is more than 4° past the boundary, so a cursor resting on a boundary does not flicker.
- **Turning**: step one pose (22.5°) at a time towards the target, at most one step every 50 ms, the short way round. Going from up to down takes 8 steps ≈ 0.4 s and reads as turning the head instead of snapping. Entering and leaving the gaze also goes through this (the idle pose is treated as "facing the viewer" and enters/leaves directly; no intermediate exists for it).
- The hit region (window region) follows the shown pose, as it already does for every frame; each pose's runs are precomputed at load.

### 4.5 Gaze and the other states

| State | Gaze | Notes |
|-------|------|-------|
| Rest | Yes | The normal case |
| Blink | Yes, after the blink ends | Blinks are suspended while gazing (look poses have no blink); the next blink is rescheduled when the gaze ends |
| Wave (click while awake), Review (one-shot) | No while it plays | Gaze picks up again when the one-shot ends, if the mouse is still being followed |
| Drag, slingshot, stalked, walking home | No | Tracker reset; the pet is busy with the mouse in another way |
| Falling asleep, sleeping | No | Polling stops entirely |
| Waking up (jump or auto-wake) | No while it plays | Needs a fresh 0.6 s of movement after |
| Chat window, `Rest` | Yes | The chat pet uses the same tracker |
| Chat window, Working (running), Waiting, Failed, Review | No | Chat states always win; they say something the gaze does not |
| Double-click pending (chat about to open) | No change | It finishes in ≤ 0.4 s |

Clicks: the cursor is on the pet when you click, so it is inside the deadzone and the pet is already showing its idle face. A click plays the wave as today.

### 4.6 Reading the global mouse position cheaply

- **Polling `GetCursorPos` (recommended).** The pet window already runs a 33 ms ticker forever and already calls `platform::cursor_pos()` in drags. Adding one call per tick while awake costs a user-mode call that reads a shared value: negligible. While asleep, or for v1 pets, or with the option off, the call is skipped. When the pet is resting with nothing changing, the tick could even slow to 100 ms until movement starts; not needed for cost, optional.
- **`WH_MOUSE_LL` global hook (not recommended).** Every mouse event in the whole system would go through Botcito's UI thread. If that thread stalls (gpui layout, a slow chat render), the mouse lags for the user everywhere, and Windows silently removes hooks that exceed `LowLevelHooksTimeout`. It also looks like input monitoring to security tools. It would only be needed for sub-tick precision, which a pose that changes at most every 50 ms does not need.
- **Raw input (`WM_INPUT` with `RIDEV_INPUTSINK`).** Gives relative mouse deltas, not the pointer position (acceleration, touch and pen are lost), and still needs a window message pump path. No benefit over polling here.
- Coordinates: `GetCursorPos` and `platform::window_rect` are both physical pixels in the virtual screen, so multi-monitor and mixed DPI work without conversion (the app is per-monitor DPI aware through gpui).

### 4.7 Pets without look images

`Pet::look` is `None`; the tracker is never fed and `GetCursorPos` is never called for gaze. Every animation and timing is exactly as today.

### 4.8 Waking on its own

- New setting `auto_wake_minutes` (0 = off). Options row "Wake up on its own every" with a stepper and "Off", same style as "Annoyed after (clicks in a row)". Choices: Off, 5, 10, 15, 20, 30, 45, 60 min. **Default: 15 min.**
- The actual delay is random in 0.75× to 1.25× of the setting, so it does not feel like a clock. The timer starts when the pet is fully asleep (`Sleep`), and is cancelled by any wake-up.
- Animation: a new `Stir` sequence, the falling-asleep frames played backwards (failed row columns 4 → 0, slowed), then rest. It is calmer than the jump used for a click, so a pet that wakes alone does not look startled. For v2 pets, it may then look left and right once using the look poses (a "looking around" beat). Open question.
- After waking it is fully awake: the gaze works, blinks resume, and `last_interaction` is set to the wake moment, so with no activity it falls asleep again after the normal "Fall asleep after" time.

### 4.9 What counts as activity (resets the "fall asleep after" timer)

| Candidate | Today | Proposal |
|-----------|-------|----------|
| Click, double-click, drag, slingshot, stalked on the pet | Yes | Yes (unchanged) |
| Walking home after a slingshot | Yes | Yes (unchanged) |
| Chat window open (pet is in the chat, never sleeps there) | Timer reset when it closes | Unchanged |
| Chat activity while the chat is minimized (a reply streaming, a card waiting, a message sent from the taskbar-restored chat) | No | **Yes**: every agent event resets the timer, so the pet does not fall asleep while its own conversation is working |
| Mouse moving anywhere on the screen | No | **No** |
| Gazing at the mouse | n/a | **No** (it is just a reaction to mouse movement anywhere) |

Why not mouse movement: with it, the pet would almost never sleep while the user works, which changes what "Fall asleep after" means today, and the auto-wake would rarely matter. Without it, the pet watches you for a while and then gets bored and sleeps, which reads as a pet. This is the main decision for the owner (D1 below).

## 5. Recommendation

1. Load v2 by trusting the image (4.1 A), keep v1 untouched, update the bundled Otto and Gesia to the owner's v2 packages, update `docs/codex-pet-format.md` and the bundled-layout test.
2. Add a shared gaze tracker (4.3-4.5) fed by `GetCursorPos` on the existing ticker, only while awake and only for pets with look poses, plus an Options toggle "Follow the mouse with its eyes" (default on).
3. Add auto-wake with a 15-minute default, random ±25%, "Off" choice, and the `Stir` animation.
4. Activity = interactions with the pet plus chat activity; not global mouse movement.

One OpenSpec change, `pet-gaze-autowake`, with three capabilities: `pet-format-v2`, `pet-gaze`, `pet-auto-wake`.

## 6. Open questions for the owner

- **D1. Activity**: confirm that mouse movement anywhere does **not** keep the pet awake (only pet interactions and chat activity do).
- **D2. Auto-wake default**: 15 minutes, ±25% random, choices Off/5/10/15/20/30/45/60. OK?
- **D3. Auto-wake animation**: calm "stir" (falling-asleep frames backwards), or the same jump as a click? For v2 pets, add a short look left/right after waking?
- **D4. Gaze toggle**: add "Follow the mouse with its eyes" in Options (default on), or no option?
- **D5. Gaze in the chat window**: follow the mouse there too while the chat pet is at rest (recommended), or only in the floating pet window?
- **D6. Idle row column 6**: the v2 art has 7 idle frames (guide: 6). Leave column 6 unused (recommended) or add it to the blink?
- **D7. Binary size**: accept the ~3 MB larger binary with the lossless v2 sheets (recommended), or re-encode them lossy?
- **D8. Deadzone and turning**: deadzone = the pet's own window (plus half its height), turning one pose per 50 ms. Fine as defaults, or should these be tuned by eye during apply?
