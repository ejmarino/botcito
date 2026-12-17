# Proposal

## Why

The mode where the pet runs away from the mouse starts after 10 clicks in a row, so it is hard to find and easy to trigger by accident. It also stays on one monitor, and it only moves with a continuous push. The owner asked to turn it into "Agarrame si podés": started on purpose, across monitors, and with satellite-like gas thrusters.

This change is approved by the owner. It builds on `multi-monitor`.

## What Changes

- **Name**: "Catch me if you can" in English and "Agarrame si podés" in Spanish, wherever the UI names the mode.
- **Start**: Alt + press on the pet, instead of repeated clicks. The keys are chosen in Options like the slingshot's, and none means off. **BREAKING**: the repeated-clicks trigger and its setting are gone.
- **No shared keys**: the slingshot and this mode can never use the same combination.
- **Take-off**: the pet leaves at once with a jump upwards. The red "!" and the pause before running are removed.
- **Several monitors**: the escape uses the throw's travel area, collision rules and range setting. The setting's label covers both.
- **Gas jets**: a third choice in "Propulsion", and the new default. Short jets push the pet, which drifts between them. Fire and Bubbles keep today's way of escaping.
- **Distance**: the pet starts to move away at twice today's distance.
- **New recipe action** `stalked_thrusters`, so each pet can change the frames used with the gas jets.

## Capabilities

### New Capabilities
- `catch-me-mode`: how the mode starts, how the pet escapes and with which propulsion, where it can go and when it ends.

### Modified Capabilities
<!-- None: openspec/specs/ is empty. `multi-monitor` and `pet-animation-recipes` are still open changes. -->

## Impact

- New `src/flight.rs`: position, speed, collisions and scale of a pet in an overlay, shared by the slingshot and this mode.
- `src/stalked.rs`, `src/slingshot.rs`, `src/overlay.rs` (smoke drawing shared), `src/pet_view.rs`, `src/chat/mod.rs`, `src/recipes.rs`, `src/config.rs`, `src/windows_ui.rs`, the locale files.
- `assets/pets/*/animations.json`, `docs/pet-recipes.md`, `docs/codex-pet-format.md`, `README.md`, `PRODUCT.md`.
- No new crates and no image assets.
