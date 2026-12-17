# Proposal

## Why

Botcito handles one monitor at a time. A thrown pet bounces inside the monitor it was launched from, and the saved position is checked only once, at startup. If a monitor is unplugged while Botcito runs, nothing brings the pet back. The owner wants the pet to travel across monitors and, above all, never to end up somewhere it can't be reached.

## How it works today

| Part | Today | Across monitors |
|------|-------|-----------------|
| Saved position | Window top-left in screen pixels, saved after a drag, a landing, the end of stalked mode and every chat close | Works, negative coordinates included |
| Startup check | Kept if the centre of the pet window is on any monitor; otherwise the bottom right corner of the primary | Works, but only runs at startup |
| Dragging | The window follows the mouse | Works on every monitor |
| Slingshot | Overlay over the work area (screen without the taskbar) of the monitor holding the pet; all four sides are walls | One monitor only |
| Walk home | Straight line to the release point | Always on one monitor, so it never had to go round anything |
| Stalked escape | Same overlay and walls as the slingshot | One monitor only |
| Chat window | Opens around the pet and shrinks to fit the pet's monitor. Restoring a minimized chat does not check the fit | Opens well on any monitor; a restored chat can stick out |
| Monitor changes while running | Nothing in Botcito reacts. Windows may or may not move the window | **The pet can be lost** |

There is a second way to lose the pet, even with one monitor. The open chat can be dragged by its title bar until the pet, at its bottom right corner, is below the screen. Closing the chat then leaves the pet there and saves that position.

## What Changes

- **Throwing range setting** in Options: **All monitors** (default) or **Stay on its monitor** (today's behaviour). With one monitor both are the same.
- **All monitors**: the thrown pet passes through the parts of an edge that have another monitor on the other side and bounces off the parts that don't. The pet is a box: it passes only where its whole side fits through the opening, and otherwise hits the solid part.
- **Walk home across monitors**: the pet goes through the openings between monitors instead of cutting across areas that no screen shows.
- **Valid position**: a position is valid when at least a quarter of the pet's body is on active monitors. If it isn't, the pet goes to the bottom right corner of the primary monitor.
- **Monitor changes while running**: when a monitor is removed, added or rearranged, or its resolution, scale, taskbar or primary role changes, Botcito checks the pet again. This also covers throws, walks and the chat window.
- **The saved position survives a missing monitor**: the pet waits in the default place and goes back when the monitor returns, unless the user moved it meanwhile.
- **Dropping or closing the chat off screen**: the pet is moved to the nearest place where it is fully visible.
- **Different scale per monitor**: in flight, the pet takes the size it should have on the monitor it enters and keeps the same apparent speed.
- **Tray item "Bring the pet back"**: takes the pet to the default place.

## Capabilities

### New Capabilities
- `pet-throwing-range`: where a thrown pet can go, how it collides with any monitor layout, how it changes scale and how it walks home.
- `pet-placement`: what counts as a valid position, the default place, what happens when monitors change, and when the saved position is kept or replaced.

### Modified Capabilities
<!-- None: openspec/specs/ is empty. -->

## Impact

- New `src/monitors.rs`: pure geometry over a list of monitor rectangles, with unit tests. It has no gpui or Win32 types.
- `src/platform.rs`: list the monitors (full area, work area, scale, primary). This needs the `Win32_UI_HiDpi` feature of the `windows` crate already in use. No new crates.
- `src/slingshot.rs`, `src/overlay.rs`, `src/stalked.rs`, `src/pet_view.rs`, `src/app.rs`, `src/chat/mod.rs`.
- `src/config.rs`: one new field. Old settings files load with its default, and `position` keeps its format.
- `src/windows_ui.rs`, `locales/en.json`, `locales/es.json`, `README.md`.

## Non-goals

- Stalked mode crossing monitors. It will, with the same travel area and range setting, but the owner changed that mode as a whole, so it is specified and built in the change `catch-me-mode`, on top of this one. Here it only learns to end when the monitors change.
- Choosing a monitor for the pet, or keeping one position per monitor setup.
- Remembering monitors by identity. Positions stay plain screen coordinates (design D6).
