# Design

## Context

See `proposal.md` for the motivation and `docs/explore/pets-v2-gaze.md` for the format guide, the v2 package analysis and the options considered. The current state that shapes the approach:

- `src/pet.rs` loads rows `0..MIN_ROWS` (0-8). For each row it keeps the non-empty leading cells as `PetFrame`s (image, blurred shadow, hit-region runs). The size check already accepts 11-row sheets. `Manifest` has no version field.
- `src/pet_view.rs` drives the floating pet with an `Anim` enum. Each `Anim` maps to a timed `(col, ms)` sequence on one row (`seq`, `frame_at`). A ticker runs every 33 ms (8 ms while dragging) for the whole life of the window, even while asleep. `last_interaction` plus `sleep_after_secs` drives `FallAsleep` and then `Sleep`. Only a click or opening the chat wakes the pet (`Wake`, the jumping row).
- `platform::cursor_pos()` (`GetCursorPos`) and `platform::window_rect()` both return physical virtual-screen pixels. They are already used every tick during drags.
- While the chat window is open, `PetView` is hidden and returns early from `tick`. The chat (`src/chat/mod.rs`) draws the pet with its own `anim`/`anim_start` and tick (Working, Waiting, Review, Failed, Rest, Blink). When the chat is minimized, the pet goes back to its own window through `end_chat`, while a turn may still be running in the chat.
- Options rows are built in `src/windows_ui.rs` with stepper buttons, for example "Fall asleep after" and "Annoyed after (clicks in a row)" with "Off".

## Goals / Non-Goals

**Goals:**
- One gaze implementation, pure and unit-tested, used by the floating pet window only.
- Zero extra cost for v1 pets, for sleeping pets and when the option is off.
- Keep every existing animation, timing and interaction unchanged when gaze is not active.

**Non-Goals:**
- Gaze in the chat window, or while any chat window exists (open or minimized), in the slingshot and stalked overlays, or while walking home.
- Using look poses for anything other than following the mouse and the optional look-around after auto-wake. Looking at the chat input or at notifications is out of scope.
- Writing v2 packages, or converting v1 pets to v2.
- Per-pet gaze or auto-wake settings. Both are app-wide.

## Decisions

### D1. Look poses: a separate `Pet::look`, detected from the image
`Pet` gets `look: Option<Box<[PetFrame; 16]>>`, indexed by direction (0 = up, clockwise). It is filled only when the sheet has ≥ 11 rows and all 16 cells of rows 9-10 are non-empty. `Manifest` gains `sprite_version_number: Option<u32>`. When it disagrees with the image, it is logged (`eprintln!`, as other load notes) and otherwise ignored.
*Alternative*: push rows 9-10 into `rows` and treat them like other rows. Rejected: `Pet::frame()` clamps and falls back, so a partial look row would silently give wrong directions. A typed array makes "complete or nothing" explicit.
*Alternative*: trust `spriteVersionNumber`. Rejected: Botcito never refuses a pet with a usable idle row, and the guide itself warns that the JSON field alone does not make a v2 pet.

### D2. Rendering a pose: `Frame` source instead of `(row, col)` everywhere
Today `PetView.shown` and `sprite()` take `(row, col)`. Add a small `FrameRef` enum, `Cell(row, col) | Look(dir)`, with `Pet::frame_ref(FrameRef) -> &PetFrame`. `sprite()` and `update_region()` take a `FrameRef`; the chat renderer passes `FrameRef::Cell`, since it never shows a look pose. Change detection keeps working because `FrameRef` is `Copy + Eq`.
*Alternative*: encode look poses as fake rows 9/10. Rejected for the same reason as D1, and because the 16 directions are one index, not two.

### D3. Gaze is an overlay state, not an `Anim`
Gaze is not a timed sequence, so it does not fit `seq`. `PetView` owns a `gaze::Tracker`. Each tick:

1. If gaze is allowed (awake, `anim` is `Rest` or `Blink`, no drag, no overlay, no walk, no chat window (`AppState.chat_window` is `None` and the pet is not in the chat), pet has look poses, option on), read `cursor_pos()` and call `tracker.update(now, cursor, eye_point, deadzone_rect)`. Otherwise call `tracker.reset()` (or `tracker.pause()`, see below) and do not read the cursor.
2. `tracker.pose()` returns `None` (not following), `Some(Idle)` (deadzone) or `Some(Dir(n))`.
3. While `anim == Rest` and the pose is `Some`, the shown frame is the pose (`Idle` is idle col 0, which is the same as Rest). A `Blink` that is playing finishes first. Blinks are not started while following, and `next_blink` is rescheduled when following ends.

`reset()` clears everything, so a new 0.6 s streak is needed. It is used for sleep, falling asleep, drag, overlay, walk, a chat window existing, option off and pet change. `pause()` keeps the "following" flag and the last-movement time but stops sampling. It is used for one-shot animations (Wave, Wake, Stir). When the one-shot ends, sampling resumes and the 2 s stillness rule decides whether following continues. This matches the "click while following" scenario.

### D4. Tracker rules (`src/gaze.rs`, no gpui or Win32 types)
- Constants: `START_AFTER = 600 ms`, `STOP_AFTER = 2000 ms`, `MOVE_EPS = 3 px` (Chebyshev distance between samples), `STREAK_GAP = 150 ms`, `HYSTERESIS = 4°`, `STEP_EVERY = 50 ms`.
- Streak: `streak_start` is set on the first moving sample. It is cleared if no moving sample arrives within `STREAK_GAP`. Following starts when `now - streak_start > START_AFTER`. While following, `last_move` is updated on each moving sample, and following ends when `now - last_move >= STOP_AFTER`.
- Target: `angle = atan2(dx, -dy)` in degrees, normalised to [0, 360). `target = round(angle / 22.5) % 16`. Keep the current target unless the angle is more than `11.25 + HYSTERESIS` degrees from the current target's centre.
- Deadzone: the cursor inside the pet's window rect grown by half its height gives `Idle`.
- Stepping: the shown direction moves one index towards the target, the short way round, at most every `STEP_EVERY`. `Idle` to a direction (and back) is a direct switch. Idle faces the viewer and has no neighbour in the ring.
- The eye point is the body box (`Pet::body`) centre x, and its top + 30% of its height for y, in cell pixels. It is mapped to screen with the window rect (the window size already includes scale and DPI). The float lift is ignored (a few pixels).
- Inputs are `Instant` and `(i32, i32)`, so tests drive time and positions directly.

### D5. Pointer source: poll `GetCursorPos` on the existing tick
There is no new thread, timer or hook (see explore §4.6). `WH_MOUSE_LL` would put Botcito's UI thread in the path of every mouse event in the system, so a gpui stall would lag the whole desktop. Windows also silently drops hooks that time out. Raw input gives deltas, not positions. The poll is skipped whenever gaze is not allowed, so a sleeping pet, a v1 pet or the option off do not read the cursor at all.

### D6. No gaze while a chat window exists (owner decision)
The owner decided that gaze runs only when there is no chat window. The chat view gets no tracker and keeps drawing rows exactly as today. `PetView` treats "a chat window exists" as not allowed: `in_chat` (pet inside the open chat, `tick` already returns early) or `AppState.chat_window.is_some()` (covers the minimized chat, where the pet is back in its own window). Both reset the tracker, so after the chat closes a new 0.6 s streak is needed. The cursor is not sampled while a chat window exists.
*Alternative considered in the proposal*: gaze in the chat while the chat pet is at rest. Dropped by the owner.

### D7. Auto-wake
- `Config.auto_wake_minutes: u32`, `#[serde(default)]` to 15. 0 = off. Choices are in `config::AUTO_WAKE_CHOICES = &[0, 5, 10, 15, 20, 30, 45, 60]`.
- `PetView.wake_at: Option<Instant>` is set when `FallAsleep` finishes and `Sleep` starts: `now + setting × U(0.75, 1.25)`. It is cleared on any wake-up (click, open chat, resume chat, slingshot, stalked) and when the setting changes. A changed setting re-arms the timer from the change if the pet is asleep.
- When `now >= wake_at`, set `Anim::Stir` and `last_interaction = now`. `Stir` is a new non-looping sequence: falling asleep played backwards (see D12 for v2 pets; for v1 pets the failed row `(4, 500), (3, 360), (2, 300), (1, 260), (0, 260)`). Then it goes to `Rest`, as every finished one-shot does.
- Implementation note: the timer lives in a small `AutoWake` value (`arm`, `cancel`, `due`); `set_anim` cancels it on any change away from `Sleep`, and `apply_config` re-arms it from now while asleep.
- The optional look-around after `Stir` for v2 pets (explore D3) is not in this change unless the owner asks. The tasks keep a placeholder note.
- The chat never sleeps, so auto-wake lives only in `PetView`.

### D8. Activity and the minimized chat
`PetView` gets `pub fn note_activity(&mut self)`, which sets `last_interaction = now` and, if asleep, wakes the pet with `Wake`. The chat calls it on the pet window (through the handle it already uses for `end_chat`) when it sends a message, receives an agent event or shows a card while it is in `Phase::Minimized`. It is throttled to once per second, because streaming events are frequent. While the chat is open, the pet is in the chat and never sleeps, so nothing changes there. Gaze does not call it.

Waking on chat activity while minimized: if a reply arrives while the pet sleeps, it wakes with the jump. This follows from "chat activity is activity", and it is the visible signal that the minimized chat did something.

### D9. Options and strings
There are two rows in the behaviour group, next to "Fall asleep after" and "Blink every":
- `options.gaze_follow`: "Follow the mouse with its eyes" / "Seguir el mouse con la mirada" (checkbox, like "Soft shadow").
- `options.auto_wake`: "Wake up on its own every" / "Despertarse solo cada", stepper over `AUTO_WAKE_CHOICES`, with `options.off_short` for 0 and `options.minutes` for the rest.

The gaze row shows for every pet. When the current pet has no look poses, the row adds `options.gaze_needs_v2`: "This pet has no look poses (codex-pet v2)" / "Esta mascota no tiene poses para mirar (codex-pet v2)", so the option does not look broken.

### D10. Bundled assets
Copy `pet.json` and `spritesheet.webp` from the owner's two packages into `assets/pets/otto` and `assets/pets/gesia` byte for byte, with nothing executed. Keep `personality.md`. Keep the repo's line endings for `pet.json`. `bundled_pets_match_the_codex_layout` changes to expect `[7, 8, 8, 4, 5, 8, 6, 6, 6]` and a complete `look`. A new test builds a 9-row sheet in memory from a bundled sheet (crop) and asserts that `look` is `None`.

### D11. Guide frame timings (owner requirement, option B)
Every `Anim` that plays a guide state uses the guide's per-frame values exactly (see the `pet-format-v2` spec). Compared with the code before this change, three were off and are fixed: `DragRight`/`DragLeft` (used by timed walking home) end with 220 ms instead of 120; `Working` ends with 220 instead of 120; `Review` ends with 280 instead of 400. `Blink`, `Wave` and `Wake` (jumping) already matched. Later, D13 replaced the chat's `Waiting` state with idle and made `Failed` play the whole failed row with the guide timings (140 ms, last 240). `Pet::waving_col` (stalked mode) already uses 140/280.

The guide does not time these Botcito-only uses, so they keep slow values chosen for how they read:

| Use | Row / columns | Timing | Why |
|-----|---------------|--------|-----|
| Rest | idle col 0 | held | a still pose between blinks |
| Fall asleep (v1 pets) | failed cols 0-4 | 260, 260, 300, 360, 500 | slumping slowly into sleep |
| Sleep (v1 pets) | failed cols 4-5 | 1200, 1200, looping | slow breathing; 140 ms would read as fidgeting |
| Stir, auto-wake (v1 pets) | failed cols 4-0 | 500, 360, 300, 260, 260 | falling asleep backwards |
| Fall asleep, sleep, stir (v2 pets) | waiting cols 0-2, 3-5, 2-0 | see D12 (`pet_view::sleep_timing`) | slow breathing; the guide waiting timings were too fast for sleep |
| Look poses | rows 9-10 | held while following; one 22.5° step at most every 50 ms | the guide gives no timing for look poses |

Drag running frames advance with distance (capped by "Max animation speed when dragging"), and slingshot/stalked flight frames advance with speed; these are not time-based and are unchanged. A unit test pins every `seq` to the table above and to the guide values, so a change to either group shows up in review.

### D12. v2 pets sleep on the waiting row (owner decision, option B)
The owner drew the waiting row (row 6) of the v2 Otto and Gesia as falling asleep: col 0 eyes open, cols 1-2 drowsy (Otto's col 2 already has closed eyes, Gesia's is half closed), cols 3-5 eyes closed with small changes, the sleeping look. So for a pet with v2 look poses (`Pet::has_look()`), `seq_for(anim, true)` maps:

| Anim | Waiting row columns | Timing (Botcito, `pet_view::sleep_timing`) |
|------|---------------------|--------------------------------------------|
| `FallAsleep` | 0, 1, 2 once | 500, 500, 500 (`FALL_ASLEEP`) |
| `Sleep` | 3, 4, 5 looping | 1200, 1200, 1600 (`BREATH`, one breath ≈ 4 s) |
| `Stir` | 2, 1, 0 once, then `Rest` | 250, 250, 250 (`STIR`) |

Sleep uses its own slow timings, not the guide's waiting-row timings. A first version used the guide values (150/150/260 ms), and the owner found the loop far too fast: about two breaths per second. The values are named constants in one module (`pet_view::sleep_timing`) so they are easy to tune by eye. The chat's `Waiting` state still uses the guide's waiting-row timings, since that is the guide state it plays.

Pets without look poses (v1) keep the failed-row sleep of D11. In a v1 pet, row 6 is a real "waiting" animation, and the approved spec keeps v1 pets unchanged. The choice is tied to "has look poses" and not to a separate flag in `pet.json`, because the codex-pet format has no field for "waiting row drawn as sleep".

**Owner decision, may be revisited later**: a third-party v2 pet whose waiting row is drawn as a normal "waiting" animation, not as sleep, also sleeps on it. Its sleep would look like waiting with "z"s. The owner chose to keep this for now. A per-package opt-out would need a Botcito-only file or field, which this change does not add.

The chat's waiting state no longer uses the waiting row (D13).

### D13. Pet states in the chat (owner decision)
For all pets, the chat picks the pet's state with one pure function, `chat_anim(typing, turn_active, open_cards)`:

| Condition (first that applies) | State | Row |
|--------------------------------|-------|-----|
| The user typed in the chat input or a card field less than `TYPING_REVIEW_HOLD` (3 s) ago | `Review`, looping | 8, guide timings |
| Claude's turn is active and no card waits for an answer | `Working`, looping | 7, guide timings |
| Otherwise (nothing going on, a card waiting, reply finished) | `Rest` with the normal blink | 0 |

- `TextInput` emits a new `InputEvent::Edited` from its two text-replacing paths (typing, IME, backspace, delete, paste, cut). The chat input and the card fields call `note_typing()`, which stamps `typed_at` and re-picks the state. Sending clears `typed_at`, so the running row shows at once.
- Agent events (`Thinking`, text, tool start), cards opening, being answered or cancelled, and the end of a turn call `settle_anim()` instead of setting a fixed state. The chat tick re-picks the state every frame, so the 3 s hold ends on time. Typing wins over the running row because it reacts to what the user is doing right now; it lasts only 3 s after the last keystroke.
- Dragging the pet with the chat open does not play the drag rows (owner decision). Past the click threshold, a press on the pet (`Gesture::Pet`) becomes the title bar's `Gesture::Move`, so both drags are the same code and neither touches the pet's state. Nothing plays on release either: the chat never had a drop or walk-home animation. With no chat open, or with it minimized (the pet is then in its own window), dragging keeps the drag rows.
- One-shot states keep playing until done and then go to idle: `Failed`, the wave on a double click, the jump on waking.
- `Failed` plays the whole failed row (cols 0-7, 140 ms, last 240) once, then `Rest`. It is set when a turn ends with an error, when the process exits with an error or crashes (even without an active turn), and when a setup card appears.
- `Anim::Waiting` is removed: nothing plays the waiting row as "waiting" any more. Only v2 sleep uses it (D12). `Review` now loops. The pet window maps a handed-back `Review` to `Rest`, since typing only happens in the chat.
- `chat_anim` and the pinned timings are covered by unit tests.

## Risks / Trade-offs

- [The binary grows by about 3 MB and RAM by about 5 MB per loaded v2 pet (16 frames with shadows)] → Acceptable for a desktop pet. A lossy re-encode is possible later without code changes.
- [Load time is about +25%, from the shadow blur on 16 more frames] → It is measured during apply. If it is noticeable, blur the look-pose shadows lazily on first use.
- [The pose changes the hit region often while following (SetWindowRgn per step)] → At most 20 changes per second, and the runs are precomputed. Today's drag already changes the region at up to 30 fps.
- [Gaze makes the pet "busy" in a way the user did not ask for] → It can be turned off in Options, and it stops after 2 s of stillness.
- [A pet that wakes on its own while the user is in a full-screen app or presenting] → The pet is already always visible when awake. The interval is long and can be set to Off. A "do not wake in full-screen" rule could be added later.
- [Third-party v2 pets whose look poses are drawn with a different 0° or direction] → The guide defines it. Wrong art is the package's problem, and the option can be turned off.

## Migration Plan

- `config.json` gains two fields with serde defaults. Old files load. Downgrading ignores the unknown fields.
- No data migration. Rollback means reverting the branch. The v1 bundled assets stay in git history.

## Open Questions

These have defaults in the specs and tasks. Changing any of them changes only constants or one line of text, not the approach:

- Auto-wake default and choices (15 min, ±25%, Off/5/10/15/20/30/45/60).
- Whether a pet that wakes on its own does a short look left/right with its look poses (default: no).
- Deadzone size and turning speed (window + half its height, 50 ms per 22.5°), to tune by eye during apply.
- Whether the 7th idle frame is used in the blink (default: no).
- Accepting the lossless v2 sheets (+3 MB) instead of re-encoding.

Decided by the owner before apply: mouse movement elsewhere does **not** count as activity; the gaze option exists, on by default; gaze does **not** run while a chat window exists (D6); auto-wake 15 min ±25% with Off; lossless v2 sheets; idle column 6 unused; no look-around after auto-wake.
