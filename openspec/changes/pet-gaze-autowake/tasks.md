# Tasks

All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never touch or stop the owner's Botcito running from `E:\Development\botcito\target\debug`.

## 1. codex-pet v2 loading

- [x] 1.1 Add `sprite_version_number: Option<u32>` to `Manifest` and a `FrameRef { Cell(row, col), Look(dir) }` with `Pet::frame_ref()` in `src/pet.rs`. Verify: `cargo test` passes and existing callers compile unchanged through `Pet::frame()`.
- [x] 1.2 Load `Pet::look: Option<Box<[PetFrame; 16]>>` from rows 9-10 when the sheet has ≥ 11 rows and all 16 cells are non-empty. Log when it disagrees with `spriteVersionNumber`. Verify with unit tests: a full 11-row sheet gives `Some`; a 9-row sheet with version 2 gives `None` and loads; an 11-row sheet with one transparent look cell gives `None`.
- [x] 1.3 Make the blink, icon, body box and region code accept an idle row with more than 6 frames (the blink keeps columns 0-5). Verify with a test that a 7-frame idle row loads and `seq(Anim::Blink)` uses columns 0-5 only.

- [x] 1.4 Make every guide state use the guide's per-frame timings (fix the last frame of running-right/left to 220, working to 220, review to 280), keep the Botcito-only partial uses as documented in design D11, and add a unit test pinning each `seq` to the guide values and to the D11 table. Verify: `cargo test pet_view::` passes and the test lists every `Anim`.

## 2. Bundled pets to v2

- [x] 2.1 Copy `pet.json` and `spritesheet.webp` from `C:\Users\emiliano\Downloads\otto-codex-pet` and `...\gesia-codex-pet` into `assets/pets/otto` and `assets/pets/gesia` as data only (copy, run nothing), keeping `personality.md` and the repo's line endings. Verify: both sheets are 1536 × 2288 and `git diff --stat` shows only those four files.
- [x] 2.2 Update `bundled_pets_match_the_codex_layout` to expect `[7, 8, 8, 4, 5, 8, 6, 6, 6]` and `look.is_some()`. Add a test that crops a bundled sheet to 9 rows and gets `look == None`. Verify: `cargo test pet::` passes, including the personality seed tests.

## 3. Gaze tracker

- [x] 3.1 Add `src/gaze.rs` with `Tracker` (`update`, `pause`, `reset`, `pose`) and the constants from design D4, with no gpui or Win32 types. Verify with unit tests driven by synthetic `Instant`s and positions: a 0.3 s flick does not start; 0.7 s starts; a 150 ms gap keeps the streak; 2 s still stops; a 1 s pause keeps following; pause/resume after a one-shot keeps following.
- [x] 3.2 Angle-to-pose mapping, deadzone, hysteresis and stepping. Verify with unit tests: a cursor right of the eye at head height gives direction 4; above gives 0; below gives 8; inside the deadzone gives `Idle`; a cursor 1° past a boundary does not switch; going from 0 to 8 passes through 8 intermediate steps no faster than 50 ms each, the short way round.

## 4. Gaze in the pet window

- [x] 4.1 Wire the tracker into `PetView::tick`. Sample `cursor_pos()` only when allowed (awake, `Rest`/`Blink`, no drag, overlay or walk, look poses present, option on). Use `reset` and `pause` as in design D3. Show the pose through `FrameRef`, suspend blinks while following and reschedule them after. Verify by running the app with v2 Otto: each scenario of "Gaze starts after sustained movement", "Gaze stops after 2 seconds of stillness", "Pose points at the pointer" and "Gaze yields to other states".
- [x] 4.2 Make `update_region` and `sprite()` take `FrameRef`, so the hit area follows the shown pose. Verify by running the app: while following, clicks land only on the visible pet, and the area outside it clicks through.
- [x] 4.3 Check that a v1 pet never samples the cursor for gaze. Verify with a test or a debug counter on the sampling path that stays at 0 with a v1 pet and with the option off, and by running the app with a v1 copy of Otto from git history: behaviour is unchanged.

## 5. No gaze while a chat window exists

- [x] 5.1 In `PetView`, treat `in_chat` or `AppState.chat_window.is_some()` as "gaze not allowed" (reset the tracker, no cursor sampling); the chat renderer passes `FrameRef::Cell`. Verify with a unit test of the allow rule, and by running the app: the "Chat open", "Chat minimized" and "Chat closed" scenarios of "No gaze while a chat window exists".

## 6. Auto-wake and activity

- [x] 6.1 Add `auto_wake_minutes` (default 15, `AUTO_WAKE_CHOICES`) and `gaze_follow` (default true) to `Config` with serde defaults. Verify with a test that a `config.json` without them loads with 15 and true.
- [x] 6.2 Add `Anim::Stir` (failed row 4 → 0 for v1 pets, waiting row 2 → 0 for v2 pets, design D12) and `wake_at`: armed when `Sleep` starts, randomized ×0.75-1.25, cleared on any other wake-up or setting change. On firing, `last_interaction = now`. Verify with unit tests for the delay range and the cancel-on-click rule (the delay logic is a pure function), and by running the app with a 1-minute test value: the "Pet wakes up on its own" and "Back to sleep without activity" scenarios.
- [x] 6.4 v2 pets sleep on the waiting row (design D12): `seq_for` maps `FallAsleep`, `Sleep` and `Stir` to waiting columns 0-2, 3-5 (looping) and 2-0 with the slow `pet_view::sleep_timing` constants (500 ms each; 1200/1200/1600 ms per breath; 250 ms each) when the pet has look poses; v1 pets keep the failed-row mapping. Verify with a unit test pinning the three v2 sequences and the unchanged v1 ones, and by running the app with Otto: it dozes off on the waiting row and sleeps looping its closed-eye frames.
- [x] 6.3 Add `PetView::note_activity()`. Call it from the chat, throttled to once per second, on sent messages, agent events and cards while minimized. Verify by running the app: with "Fall asleep after" at 1 minute and a long reply streaming while the chat is minimized, the pet stays awake until the reply ends ("Busy conversation while minimized"), and moving the mouse in other apps does not keep it awake ("User works elsewhere").

## 7. Options and strings

- [x] 7.1 Add the "Follow the mouse with its eyes" checkbox with the v1 hint, and the "Wake up on its own every" stepper with Off, in `src/windows_ui.rs`. Add `options.gaze_follow`, `options.gaze_needs_v2` and `options.auto_wake` to `locales/en.json` and `locales/es.json`. Verify: the locale key test passes for both languages, and running the app shows both rows in English and Spanish and saves the values to `config.json`.

## 7b. Pet states in the chat (owner decision, design D13)

- [x] 7.2 Add `InputEvent::Edited` and the `chat_anim` rule: review while typing (held `TYPING_REVIEW_HOLD` = 3 s after the last keystroke), running while Claude thinks or writes with no card open, idle otherwise (a card waiting, reply done). Remove `Anim::Waiting`, and make `Review` loop. Verify with a unit test of `chat_anim` and the updated timing pin test.
- [x] 7.3 `Failed` plays the whole failed row once with the guide timings and then goes to idle, on a turn error, a process exit with an error or a crash, and a setup card. Verify with the timing pin test.

## 8. Docs and final check

- [x] 8.1 Update `docs/codex-pet-format.md`: v2 rows used, the 7-frame idle note, the bundled pets as v2, and new rows in "How Botcito uses the rows" (gaze, stir). Verify by reading it against the specs.
- [ ] 8.2 Full check: `cargo fmt --check`, `cargo clippy --all-targets` with no new warnings, `cargo test`, and `openspec validate pet-gaze-autowake --strict`. Verify: all pass. Run the app once with each bundled pet and with a v1 pet, and go through every spec scenario.

## 9. Manual checks for the owner

The code for sections 4-7 is in and unit-tested. Checks that need real mouse movement or the owner's eyes are listed here, and task 8.2 stays open until they are done. Use a build of this branch (`CARGO_TARGET_DIR=target-worker cargo build`, then `target-worker\debug\botcito.exe`). To run it next to the installed Botcito, set `BOTCITO_ALLOW_SECOND_INSTANCE=1` and a separate `APPDATA` folder. Close the chat window before the gaze checks.

- [ ] 9.1 Gaze starts: with bundled Otto awake and resting, move the mouse in small circles far from the pet for about 1 s. Expected: after about 0.6 s the pet turns its head towards the pointer. A quick flick (under half a second) does nothing.
- [ ] 9.2 Gaze follows and stops: keep moving the mouse around the pet (above, right, below, left). Expected: the head follows through the 16 directions and turns one step at a time, never jumping across. Leave the mouse still. Expected: after 2 s the pet faces front again and blinking comes back. Judge whether the turning speed (one 22.5° step every 50 ms) looks right.
- [ ] 9.3 Deadzone: while it follows, move the pointer onto the pet and around it, within about half the pet's height. Expected: the pet faces front (idle frame), and a pointer resting on a boundary between two directions does not make it flicker. Judge whether the deadzone size looks right.
- [ ] 9.4 Click while following: while it follows, double-click the pet. Expected: the wave plays, then it keeps following if the mouse keeps moving. Click it once: the chat opens. With the chat window open, or minimized to the taskbar, the pet never turns. After closing the chat it turns again only after 0.6 s of movement.
- [ ] 9.5 Hit area: while the pet looks sideways, click just outside the turned head. Expected: the click goes to the window behind it. Click on the head: the pet gets it.
- [ ] 9.6 Drag, slingshot (Ctrl + press) and stalked (10 fast clicks): expected as before, with no turning while busy. After each one, following starts again only after a new 0.6 s of movement.
- [ ] 9.7 Sleep: set "Fall asleep after" to 1 min and keep moving the mouse elsewhere without touching the pet. Expected: it follows the mouse, then falls asleep after 1 min (waiting row: dozes off, then loops the closed-eye frames with "z"s, about one breath every 4 s). Judge whether the drowsy frames and the breathing look right; the values are in `pet_view::sleep_timing`. Moving the mouse while it sleeps does nothing.
- [ ] 9.8 Auto-wake: set "Wake up on its own every" to 5 min and let it sleep. Expected: between 3 m 45 s and 6 m 15 s it opens its eyes (waiting row backwards) and rests, blinks, can follow the mouse, then falls asleep again 1 min later. Set it to Off. Expected: it sleeps until clicked.
- [ ] 9.9 Chat activity while minimized: with "Fall asleep after" at 1 min, ask Claude something long, minimize the chat and wait. Expected: the pet stays awake while the reply streams, then falls asleep 1 min after the last event. If it is asleep when a reply event arrives, it wakes with the jump.
- [ ] 9.10 Option off and v1 pet: turn "Follow the mouse with its eyes" off. Expected: no turning. Load a v1 pet folder (for example the old Otto from git history, `git show 34616f3:assets/pets/otto/spritesheet.webp`). Expected: the Options hint "This pet has no look poses (codex-pet v2)" shows, the pet never turns, and it sleeps on the failed row as before.
- [ ] 9.11 Chat states: open the chat and do nothing. Expected: the pet is idle and blinks. Type in the input. Expected: it loops the review row, and goes back to idle 3 s after the last keystroke. Send a message. Expected: the running row at once, until the reply ends, then idle. Ask for something that needs permission. Expected: when the card appears the pet is idle; typing feedback in the card's field shows review. Judge whether the 3 s hold (`TYPING_REVIEW_HOLD` in `src/chat/mod.rs`) feels right.
- [ ] 9.12 Chat failures: make a turn fail (for example, choose a missing Claude Code program in Options, or stop the network and send). Expected: the pet plays the whole failed row once (the sad slump) and then goes back to idle. The same happens when the setup card appears.
