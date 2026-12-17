# Design

## Context

See `proposal.md` for the motivation and the table of today's behaviour. These facts shape the approach:

- All positions are physical pixels of the Windows virtual screen. The primary monitor starts at (0, 0), and monitors to the left or above have negative coordinates. gpui's manifest makes the app Per-Monitor V2 DPI aware, so every monitor is measured in the same real pixels.
- `slingshot.rs` and `stalked.rs` get one `Rect` from `work_area_at(window centre)` and treat its four sides as walls. `overlay.rs` opens one window of that size.
- `PetView::place_initially` calls `is_on_screen(window centre)`. It uses the size at the scale of the monitor where the window was created, which may not be the monitor of the saved position.
- `PetView::end_chat` always saves the position, also when the chat did not move. That would erase the saved position of a missing monitor.
- gpui resizes a window when it enters a monitor with another scale (`WM_DPICHANGED`), using the rectangle that Windows suggests.
- gpui offers `App::observe_displays`, but its events cover only bounds and refresh rate, not the work area.

Layout of the owner's computer when this was written (read only):

| Monitor | Full area (left, top, right, bottom) | Work area | Scale |
|---------|--------------------------------------|-----------|-------|
| 1, primary, 1920 x 1080 | 0, 0, 1920, 1080 | 0, 0, 1920, 1032 | 100% |
| 2, portrait, 1080 x 1920, to the right | 1920, -615, 3000, 1305 | 1920, -615, 3000, 1257 | 100% |

From monitor 1 the whole right side is open. From monitor 2 the left side is open only for y from 0 to 1032. It is a wall above that (615 px) and below it (225 px). A pet that slides right off monitor 1 falls 225 px to the floor of monitor 2. This layout is one of the test fixtures.

## Goals / Non-Goals

**Goals:**
- One pure module answers every "where can the pet be" question, tested with lists of rectangles.
- One rule decides where a resting pet belongs, used at startup and on every change.
- "Stay on its monitor" keeps today's physics.

**Non-Goals:**
- A general physics engine. The pet stays one axis-aligned box that does not rotate or tip over.
- Animating the move to the default place. The pet just appears there.

## Decisions

### D1. `src/monitors.rs`: pure geometry
`Monitor { full: Rect, work: Rect, scale: f32, primary: bool }` and `Layout(Vec<Monitor>)`. `platform::monitors()` fills it with `EnumDisplayMonitors`, `GetMonitorInfoW` and `GetDpiForMonitor`. Main functions:

- `visible_share(body) -> f32`: the part of the body on the full areas.
- `default_place(pet) -> position` and `resting_place(saved, pet) -> (position, displaced)`.
- `nearest_inside(body) -> position`: the smallest move that puts the body in a work area.
- `travel_area(range, start) -> Area`: the rectangles where a thrown pet may be.
- `Area::slide(body, axis, distance) -> (distance, Option<Contact>)`: moves until something solid.
- `Area::route(body, from, to) -> Vec<point>`: the way home.

*Alternative*: gpui's `displays()`. Rejected: it gives logical pixels, each monitor divided by its own scale. Those numbers do not form one consistent plane with mixed scales.

### D2. Full area or work area

| Use | Today | Proposed |
|-----|-------|----------|
| Is the position valid | Full area (window centre) | Full area (25% of the body) |
| Default place | Work area of the primary | Same |
| Throw, "Stay on its monitor" | Work area | Same |
| Throw, "All monitors" | Does not exist | Work areas plus the taskbar strips between two monitors |
| Stalked mode | Work area | Same |
| Nearest visible place | Does not exist | Work area |
| Chat window | Work area | Same |

Validity uses the full area because a user may want the pet standing on the taskbar, and today that is kept. Places that Botcito chooses use the work area, so a taskbar never covers them.

A strict union of work areas would make the taskbar of an upper monitor a floor that cuts it off from the monitor below. So the part of a strip that faces a touching monitor is added to the travel area. The rest of the strip stays solid.

### D3. Collision rule
The travel area is a union of rectangles, and everything outside it is solid. The box must always be inside the union. For each small time step, move on x and then on y:

1. Take the side of the box that leads the movement and the range it spans on the other axis.
2. Walk from edge to edge of the rectangles in the direction of travel. The box can advance while the rectangles there cover the whole span.
3. Stop at the first place where the span is not fully covered. That is a contact: bounce with today's `WALL_BOUNCE` or `FLOOR_BOUNCE`, and draw sparks at the centre of the solid part that was touched.

The rule needs no special cases:

| Layout | Result |
|--------|--------|
| Side by side, different heights | Open over the shared heights, wall over the rest |
| Stacked | Open over the shared width. The pet falls through to the lowest monitor |
| L shape | Each shared edge is open. The inner corner is solid |
| Gap, or only a corner touching | Solid |
| Left of or above the primary | Same, coordinates are just negative |
| Edge partly open | The box passes only if its whole side fits, otherwise it bounces |

Because step 2 walks every edge, a fast pet cannot jump over a narrow gap. The span is shrunk by 0.05 px on each side, so that resting exactly on a floor does not block sideways movement because of rounding.

In "All monitors", if the pet is released from a point outside the travel area, the flight starts at the nearest point inside. "Stay on its monitor" is the same code with a single rectangle and keeps today's start.

*Alternative*: use the centre of the pet as a point. Rejected: half of the pet would go through a wall and could be hidden.
*Alternative*: let the pet squeeze through if most of it fits. Rejected: it would have to jump vertically.

In a stacked layout, a pet thrown on the upper monitor falls to the lower one wherever they touch. That is exactly the rule the owner described. "Walk back to launch point" then returns it.

### D4. One overlay over all monitors
In "All monitors" the overlay covers the bounding box of every monitor. Smoke, sparks and the pet then cross borders with no seams. Physics stay in physical pixels relative to its corner. Areas without a monitor are simply not shown.

A window has one scale even when it spans several monitors, so sizes on screen are computed in physical pixels and divided by the overlay's own scale only when drawing. Distances in the physics (gravity, speed limits, spark sizes) use the scale of the monitor under the pet.

If the bounding box is larger than 16384 px on a side (the Direct3D 11 texture limit), that throw uses "Stay on its monitor".

*Alternative*: one overlay per monitor, all drawing the same flight. It avoids one very large window, but needs shared state, several render loops and clipping of every effect. It is the fallback if the measurement in task 3.2 is bad.
*Alternative*: move the small pet window during the flight. Rejected: smoke and sparks need the overlay.

### D5. Scale change
When the centre of the body enters a monitor with another scale, the box is resized around its centre, velocity is multiplied by new scale / old scale, and the box is pushed to the nearest place that fits and keeps the centre on the new monitor. Resizing around the centre prevents flickering between two sizes at the border. The size changes at once, as it already does when the pet is dragged.

At the end of a flight the pet window moves to its place. This can trigger gpui's own resize, which may shift the window. One helper, `place_pet`, sets the rectangle, reads it back after the scale change has been handled and corrects it. Startup and monitor changes use the same helper. It runs outside gpui updates, like the existing resize in `apply_config`. The overlay also re-applies its rectangle if gpui resized it.

### D6. Saved position and displaced pet
`config.position` means "where the user wants the pet". `resting_place` returns that position if it is valid, and the default place with `displaced = true` otherwise. A displaced position is never written to the config. No new setting or file format is needed for this.

| Option for a monitor that returns | For | Against |
|-----------------------------------|-----|---------|
| **Go back to the old place (recommended)** | A docked laptop recovers its arrangement. Also covers monitors that start late or disconnect when switched off | The pet moves without being touched |
| Stay in the new place | Simplest, never moves twice | One night with the monitor off loses the chosen place for good |

A place chosen by the user always wins: dropping the pet, a landing, the end of stalked mode, or closing a chat that was moved or resized. `end_chat` compares the pet's place with where the chat took it. If it changed, it saves it (after `nearest_inside` when it is not valid). If it did not, it saves nothing and uses `resting_place`.

Coordinates depend on the arrangement. If the user moves a monitor from right to left in Windows, the old numbers may be invalid, or may point to another monitor. In the first case the pet goes to the default place and in the second it is still visible. Both meet the goal.

*Alternative*: save the monitor's identity and a relative position. It would follow a rearranged monitor, but needs device paths and rules for identical models and changed resolutions. It can be added later without breaking the file.

### D7. Detecting changes
One timer in `app.rs` reads the layout every 500 ms. When it differs from the last one handled and two readings in a row are equal, the layout is settled and gets handled. Docking produces several changes in a row, and this treats them as one. An empty list is ignored. The read is a few cheap Win32 calls, and the pet already ticks about 30 times a second.

*Alternative*: `observe_displays`. Rejected as the only source: it misses changes of the work area, and it would need the same settling delay.

What each state does on a settled change:

| State | Action |
|-------|--------|
| Resting, asleep or minimized chat | Go to `resting_place`. Animation and sleep go on |
| Slingshot (aiming or flying), stalked | The overlay closes with a new `Outcome::Interrupted`; go to `resting_place` |
| Walking home | Stop and go to `resting_place`. The home is already the saved position |
| Dragging | Nothing until it is dropped |
| Chat open | See D9 |

A fullscreen app needs no special case. The pet moves without activation, and the settling time plus the kept position handle a temporary resolution.

### D8. Home and the walk
Home stays the release point, moved inside the travel area. It is saved at landing, as today. The walk checks whether the straight line keeps the body visible. If not, it searches the monitors (breadth first) and adds one point per opening, chosen so the whole body fits and the detour is short. If there is no such route, it walks straight, as today. In the owner's layout this matters often: from the floor of monitor 2 the straight line home can cross the hidden area below monitor 1.

### D9. Chat window
`geometry()` already fits the panel to a monitor. It becomes a function of the layout and is also used when a minimized chat is restored and on a settled change. An open chat is moved only if the pet in it is not valid or its top bar can't be reached; its target is `resting_place`. While it is open it never jumps back. After it closes, the pet goes to `resting_place` if the user did not move the chat. When the chat moves to a monitor with another scale, its scale and the pet's size are refreshed once the drag ends.

### D10. Setting and texts
`Config.slingshot_range: SlingshotRange { All, Monitor }`, saved as `"all"` or `"monitor"`, default `All`. The row goes right after "After a launch".

| Key | English | Spanish |
|-----|---------|---------|
| `options.slingshot_range` | Launch range | Alcance del tiro |
| `options.range_all` | All monitors | Todos los monitores |
| `options.range_monitor` | Stay on its monitor | Quedarse en su monitor |
| `tray.bring_back` (only if approved) | Bring the pet back | Traer la mascota |

`All` is the default because it is the behaviour the owner asked for, it changes nothing with one monitor, and placement now makes it safe.

### D11. Optional tray action
If approved, "Bring the pet back" goes above Quit. It ends any overlay or walk, clears `position` and goes to the default place; an open chat moves with the pet. It is small because it reuses D6 and D7. It also helps when the pet is on an active monitor the user can't see, such as a TV that is switched off but still connected, which no rule can detect.

## Risks / Trade-offs

- [The overlay is larger: 3000 x 1920 on the owner's computer, 2.9 times the pixels of monitor 1's overlay today] → It exists only during a throw. Task 3.2 measures it. The fallback is one overlay per monitor.
- [A transparent topmost window over every monitor can disturb a video or game on another one during a throw] → It ignores the mouse except over the pet, and lasts a few seconds. "Stay on its monitor" avoids it.
- [Both monitors of the owner are at 100%, so mixed scales can't be tried as they are] → Unit tests cover the arithmetic. One optional manual check asks the owner to set monitor 2 to 125% for a moment.
- [Windows also moves windows when monitors change, at its own pace] → Botcito acts after the layout settles, and the helper reads the result back.
- [A monitor that is off but still connected counts as active] → Windows reports it as active. The optional tray action covers it.

## Migration Plan

`config.json` gains one field with a default, so old files load. An older Botcito ignores it. Rollback is reverting the branch.

## Open Questions

The artifacts are written with the recommended answers. The owner confirms or changes them before apply:

1. Default range: **All monitors** (recommended) or Stay on its monitor.
2. When the monitor returns: **go back to the old place** (recommended) or stay in the new one.
3. Add "Bring the pet back" to the tray: **yes** (recommended). Task 6.2 is done only with a yes, and the approval adds a requirement to `pet-placement`.
4. Visible part needed: **25% of the body** (recommended). Today's check accepts a pet in a screen corner with about that much showing, so this should not move pets that stay put today.
5. Stacked monitors: **fall through to the lower one** (recommended, the literal rule) or land on the upper taskbar.
