# Tasks

Approved by the owner with the answers in `design.md`. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never close the owner's Botcito or touch `E:\Development\botcito\target`. Do not merge into main without approval.

## 1. Geometry

- [x] 1.1 Add `src/monitors.rs` with `Monitor`, `Layout`, `visible_share`, `default_place`, `resting_place` and `nearest_inside` (design D1, D2, D6). Verify with unit tests over lists of rectangles: no monitors, one, side by side with different heights, stacked, L shape, gap, left of and above the primary, 10%, 25% and 40% visible, half on each of two monitors, pet over the taskbar, pet at 30% and 200% size.
- [x] 1.2 Add `travel_area` and `Area::slide` (design D3). Verify with unit tests for every row of the D3 table, a side that is half open, an opening smaller than the pet, a step that would skip a 1 px gap, resting on a floor and sliding sideways, and taskbars between monitors and at the outer border.
- [x] 1.3 Add a randomized test (fixed seed) that runs thousands of steps in each fixture layout, the owner's included. Verify: the body never leaves the travel area.
- [x] 1.4 Add `Area::route` (design D8). Verify with unit tests: straight line when it is visible, one opening, two openings in an L shape, no route, and the body visible at every point of the owner's layout from the floor of monitor 2 to monitor 1.

## 2. Reading monitors and placing the window

- [x] 2.1 Add `platform::monitors()` with the `Win32_UI_HiDpi` feature and a fallback for other systems. Verify: a debug print on this computer matches the table in `design.md`.
- [x] 2.2 Add the `place_pet` helper (design D5) and use it in `place_initially` with `resting_place`. Verify by running a second instance with its own `APPDATA`: a saved position on monitor 2, one with negative y, and one outside every monitor, which leaves `position` unchanged in the file.

## 3. Throwing

- [x] 3.1 Add `slingshot_range` to `Config`. Verify with tests that an old file gets `All` and keeps its other values, and that both values round-trip.
- [x] 3.2 Open the overlay over the travel area's bounding box, with the 16384 px fallback (design D4). Verify by running it: the overlay rectangle is right, and the frame time of a throw is recorded with both ranges. If "All monitors" can't hold 60 fps, stop and report before going on. Measured on the owner's computer, pet at 80%: 58 fps over both monitors (3000 x 1920; 17 ms per frame, 95% under 19 ms) and 59 fps over monitor 1, the same in debug and release builds. One first frame takes about 0.12 s, before the pet moves. gpui limits windows without focus to 30 fps, which also held back throws before this change; the overlays now turn that limit off.
- [x] 3.3 Replace the four walls of `SlingshotView::step` with `Area::slide`, including the sparks at the contact, the aim preview and the start of the flight. Verify with a test that "Stay on its monitor" gives the same path as the old code for a set of launches, and by running it across both monitors.
- [x] 3.4 Scale change in flight (design D5). Verify with unit tests: size and speed from 100% to 150% and back, no flicker at the border, and the body inside the area after growing.
- [x] 3.5 Walk home through `Area::route`, and catching on any monitor. Verify by running it from monitor 2 to monitor 1.

## 4. Monitor changes

- [x] 4.1 Add the layout timer with settling (design D7) as a pure value fed with readings. Verify with unit tests: one change, several in a row, back to the original before settling, and an empty list.
- [x] 4.2 Handle a settled change when resting, asleep, walking and dragging, with the saved position kept (design D6, D7). Verify with unit tests of the rule: unplug and return, moved meanwhile, restarted meanwhile, no saved position, and walking home.
- [x] 4.3 Add `Outcome::Interrupted` for the slingshot and stalked overlays. Verify with a debug-only simulated layout change during aim, flight and stalked: the overlay closes and the pet is visible.
- [x] 4.4 Apply `nearest_inside` after a drop and a size change. Verify with unit tests: 10% visible moves and is saved, 40% stays.

## 5. Chat

- [x] 5.1 Make `geometry()` use the layout, and use it when a minimized chat is restored. Verify with unit tests for both of the owner's monitors and for a pet near the left and top edges.
- [x] 5.2 On close, save the position only if the chat moved, after `nearest_inside`; otherwise use `resting_place` (design D6). Verify with unit tests of the rule, and by running it: drag the chat down until the pet is off screen and close it.
- [x] 5.3 Move an open chat on a settled change, and refresh its scale (design D9). Verify with the simulated change: the draft and the conversation are kept, and a running reply goes on.

## 6. Options, tray and docs

- [x] 6.1 Add the "Launch range" row and its texts in `locales/en.json` and `locales/es.json`. Verify: the locale test passes, and both languages fit in the row.
- [x] 6.2 Add the tray item "Bring the pet back" (design D11) and its texts. Verify by running it when resting, flying and with the chat open.
- [x] 6.3 Update `README.md`: slingshot, position, Options and project layout. Verify by reading it against the specs.

## 7. Final check

- [x] 7.1 Run `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` and `openspec validate multi-monitor --strict`. Verify: all pass with no warnings.

## 8. Manual checks for the owner

Use `E:\Orca-WorkTrees\botcito\multi-monitor\target-worker\debug\botcito.exe`. To run it next to your Botcito, set `BOTCITO_ALLOW_SECOND_INSTANCE=1` and `APPDATA` to an empty folder first.

Monitor 1 is the 1920 x 1080 primary. Monitor 2 is the portrait one on its right, which starts higher and ends lower.

- [ ] 8.1 Throw from monitor 1 to the right. Expected: the pet crosses, falls to the lower floor of monitor 2 and walks back through the open part without hiding.
- [ ] 8.2 Throw left from the top of monitor 2, and slide left along its floor. Expected: it bounces both times. Throw left at the height of monitor 1. Expected: it crosses.
- [ ] 8.3 Choose "Stay on its monitor" and throw at the border from each monitor. Expected: it always bounces.
- [ ] 8.4 With the pet on monitor 2, disconnect it (Win+P, "PC screen only", or the cable). Expected: the pet appears in the bottom right corner of monitor 1 within about 2 seconds. Connect it again. Expected: the pet goes back.
- [ ] 8.5 Repeat 8.4 and drag the pet before connecting. Expected: it stays where you left it.
- [ ] 8.6 Repeat 8.4 during a throw from monitor 2, and with the chat open there with a draft. Expected: the pet or the chat appears on monitor 1 and the draft is kept.
- [ ] 8.7 Close Botcito with the pet on monitor 2, disconnect it and start Botcito. Expected: bottom right corner of monitor 1.
- [ ] 8.8 Drag the pet to monitor 2, right-click the tray icon and choose "Bring the pet back". Expected: bottom right corner of monitor 1. Repeat with the chat open. Expected: the chat moves with the pet.
- [ ] 8.9 Throw across and catch the pet on the other monitor by pressing on it in the air. Expected: it follows the mouse.
- [ ] 8.10 Drag the open chat by its top bar until the pet is below the screen, and close the chat. Expected: the pet appears fully visible at the nearest place.
- [ ] 8.11 Optional, mixed scale: set monitor 2 to 125% in Windows and throw across. Expected: the pet grows as it enters, lands fully visible and returns to its normal size at home. Set it back to 100%.
