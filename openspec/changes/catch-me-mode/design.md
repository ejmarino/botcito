# Design

## Context

See `proposal.md` for the motivation. In the code the mode is called "stalked" (`src/stalked.rs`). It runs in an overlay like the slingshot, with its own walls for one rectangle. Options already has a "Propulsion" row with Fire and Bubbles, which only change the drawing. Click counting lives in `PetView::on_click`.

`multi-monitor` provides `Travel` (the area, the scale under a point) and `Area::slide`.

## Goals / Non-Goals

**Goals:**
- One implementation of flying, bouncing and changing scale for the slingshot and this mode.
- Escape rules that run without a window, so tests can chase the pet with a simulated mouse.

**Non-Goals:**
- Renaming the code's `stalked_*` names. `animations.json` files already use them, and `stalked_speed` is in the settings.
- Starting the mode from the open chat.

## Decisions

### D1. Shared flight
`src/flight.rs` gets `Craft`: travel area, scale, window size, body, position and speed, with `advance(dt)` (move and bounce) and the scale change. The slingshot adds gravity and friction; this mode adds its thrust. So edges now make the escaping pet bounce a little, like a thrown one. Before, it only lost its speed against them.

### D2. Keys
`Config.catch_keys: Modifiers`, Alt by default, matched exactly like `slingshot_keys`. The overlay opens on the press, as the slingshot's does, so no click or drag ever starts. In the open chat the press is ignored.

A key button is dimmed when pressing it would give the other one's combination. A line under the row explains it, and shows only then. When a file has both equal, the slingshot wins and this mode is off: it is the older feature, and moving the mode to keys nobody chose would be a surprise.

### D3. Old settings
The new propulsion is saved in a new field, `catch_propulsion`. An older Botcito that read `"gas"` in the old `stalked_effect` field would reject the whole file and lose every setting. `Config::from_json` reads the old fields only when the new ones are missing: `stalked_clicks: 0` gives no keys, and `"bubbles"` stays. `"fire"` was the old default, so it can't be told from a choice, and becomes the new default.

### D4. Propulsion
"Gas jets" is a third choice in the existing row, not a separate setting. A separate one would leave Fire and Bubbles with no meaning while the jets are on. Choosing Fire or Bubbles is choosing today's way of escaping.

Both ways compute the same wanted speed: away from the mouse, bent by the solid edges, exponential with closeness. Between the mouse and an edge the two can cancel out. Then the pet slips out sideways, always to the same side until it is safe; the tests found corners where it stayed trapped without this. They differ in how they reach the wanted speed:

| | Fire, Bubbles | Gas jets |
|---|---|---|
| Push | Continuous, as today | Bursts of 40 to 140 ms, then 50 to 130 ms with no push, shorter when the mouse is close |
| When safe | Continuous soft brake | A small jet every 0.28 s that takes off half of the speed |

Each jet makes 60% of the wanted change, so reaching the speed takes a few of them and reads as bursts.

Jets are drawn with the slingshot's smoke, moved to `overlay::smoke_puff`: small fast puffs that widen and fade. After a push, a tiny puff sometimes comes out of one side, as if correcting the attitude. It does not change the movement.

### D5. Numbers

| Constant | Before | Now |
|----------|--------|-----|
| `SAFE_FRACTION`: safe distance, share of the work area's width | 0.10 (192 px of 1920) | 0.20 (384 px of 1920) |
| `EDGE_FRACTION`: distance at which a solid edge starts to push | 0.09 (tied to the safe distance) | 0.09 (its own constant) |
| `TAKEOFF_SPEED`, `TAKEOFF_FOR` | None | 1300 px/s upwards for 0.2 s, 260 px: about one and a half times the height of the pet at 80% |
| Pause before escaping | 0.7 s with "!" | None |
| Top speed at 100% | 3200 px/s | Same |

If the edge distance had doubled too, the edges of the 1080 px wide monitor would push over most of its width. With the same exponential curve over twice the distance, the pet starts gently further away and is as fast as before when the mouse is on it.

The take-off does not depend on "Escape speed": it is the answer to the click and must always read as a jump. It ends early if it hits something.

The mode ends when the pet is beyond the safe distance and has been still for 0.8 s. Before, it looked at the thrust instead, which is zero between jets.

### D6. Frames
`stalked_thrusters` is timed: the jumping row, columns 1, 2, 3, 2 at 180, 260, 180 and 260 ms. They are the airborne frames, with open arms, and read as floating. `stalked_annoyed` keeps its name and is now used only when escaping slowly with Fire or Bubbles.

## Risks / Trade-offs

- [Alt is also a menu key: after Alt + press, releasing Alt can highlight the menu of the app in use] → The slingshot has the same effect if set to Alt. It is in the manual checks; other keys can be chosen.
- [With both defaults the mode is easier to start by accident with Alt + drag] → It ends by itself, and can be turned off.

## Migration Plan

See D3. Going back to an older Botcito keeps every other setting and uses its defaults for this mode.
