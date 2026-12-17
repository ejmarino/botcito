# Tasks

Approved by the owner. Same working rules as `multi-monitor`, which must be done first.

## 1. Shared flight

- [x] 1.1 Add `src/flight.rs` with `Craft` (design D1) and move the slingshot to it. Verify: the slingshot tests, including the same path as the old code on one monitor, still pass.

## 2. Starting the mode

- [x] 2.1 Add `catch_keys` and `catch_propulsion`, and read old files (design D2, D3). Verify with unit tests: an old file with clicks, with clicks off, with bubbles, with fire, a file with the same keys for both, and a round trip.
- [x] 2.2 Start on the press with the keys, and remove click counting. Ignore that press in the open chat. Verify with a unit test of the rule that picks what a press does.

## 3. Escaping

- [x] 3.1 Move the escape rules to a part without a window, over `Craft`, with the new distances and the take-off; remove the "!" and the pause (design D4, D5). Verify with unit tests: it starts to move at twice the old distance; it takes off upwards with every propulsion; it bounces when there is no room above; it crosses to the other monitor only with "All monitors"; it never leaves the travel area.
- [x] 3.2 Gas jets (design D4). Verify with unit tests: there are pushes and drifts, each push goes away from the mouse, and it stops once safe.
- [x] 3.3 Corners. Verify with a unit test that, for each propulsion, each corner of the owner's monitors and several mouse positions and approaches, the pet reaches its safe distance and the mode ends.
- [x] 3.4 Draw the jets with the shared smoke. Verify by running it and with a screenshot.

## 4. Recipe, Options and docs

- [x] 4.1 Add the action `stalked_thrusters` (design D6) to the recipes and to both bundled files. Verify: the recipe tests pass, and a pet without files gets the default.
- [x] 4.2 Options: the keys row with dimmed buttons and its line, "Gas jets", and the range label for both. Remove the clicks row and its texts. Verify: the locale test passes, plus a screenshot in each language.
- [x] 4.3 Update `README.md`, `PRODUCT.md`, `docs/pet-recipes.md` and `docs/codex-pet-format.md`. Verify: no text mentions the repeated clicks or the "!".

## 5. Final check

- [x] 5.1 Run `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` and `openspec validate --strict` for both changes. Verify: all pass with no warnings.

## 6. Manual checks for the owner

Use `E:\Orca-WorkTrees\botcito\multi-monitor\target-worker\debug\botcito.exe`. To run it next to your Botcito, set `BOTCITO_ALLOW_SECOND_INSTANCE=1` and `APPDATA` to an empty folder first.

- [ ] 6.1 Hold Alt and press the pet once. Expected: it jumps up at once with the jet coming out below, with no "!", no wave and no chat, and then keeps away from the mouse.
- [ ] 6.2 Release Alt after 6.1 with another app in front. Expected: that app stays usable. Say if its menu gets highlighted.
- [ ] 6.3 Click the pet 15 times quickly. Expected: the mode does not start.
- [ ] 6.4 Put the pet against the top of monitor 2, the portrait one, and start the mode. Expected: it bounces off the top and escapes.
- [ ] 6.5 Chase it slowly, then fast, and into each corner. Expected: it reacts at about a fifth of the monitor's width, moves in jets and drifts, and never stays stuck. Judge the take-off strength and the jets.
- [ ] 6.6 Chase it from monitor 1 to monitor 2 and back. Expected: it crosses where the monitors touch. Choose "Stay on its monitor" and repeat. Expected: it stays.
- [ ] 6.7 Leave the mouse still. Expected: small jets slow it down, it stops and rests there.
- [ ] 6.8 Press on it while it escapes, after the first second. Expected: it follows the mouse.
- [ ] 6.9 Choose Fire and then Bubbles. Expected: the continuous push of before, also with the take-off upwards.
- [ ] 6.10 In Options, set the slingshot to Ctrl + Alt and try to remove Ctrl. Expected: the button is dimmed and a line explains why. Remove every key from the mode. Expected: it shows "(off)" and Alt + press does nothing special.
- [ ] 6.11 Open the chat and press the pet in it with Alt held. Expected: nothing happens and the chat stays open.
