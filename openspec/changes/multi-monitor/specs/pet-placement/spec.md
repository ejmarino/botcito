# Spec Delta

## Purpose

Guarantees that the resting pet can always be seen and reached, at startup and when monitors change, without forgetting where the user left it.

## ADDED Requirements

### Requirement: Valid position
A position SHALL be valid when at least 25% of the box around the pet's solid body is on active monitors, adding up the parts on each monitor. The full area of each monitor SHALL count, including the taskbar. Otherwise the pet SHALL count as lost.

#### Scenario: Between two monitors
- **WHEN** half of the body is on one monitor and half on another
- **THEN** the position is valid

#### Scenario: Barely visible
- **WHEN** only 10% of the body is on a monitor
- **THEN** the position is not valid

#### Scenario: Standing on the taskbar
- **WHEN** the user left the pet over the taskbar
- **THEN** the position is valid and the pet stays there

### Requirement: Default place
The default place SHALL be the bottom right corner of the primary monitor's work area, above the taskbar, with the pet fully visible at that monitor's scale. While there is no saved position, the pet SHALL go to the default place again when it changes.

#### Scenario: Never moved
- **WHEN** the user never moved the pet and the primary monitor changes resolution
- **THEN** the pet goes to the new bottom right corner

### Requirement: Position at startup
At startup the pet SHALL appear at the saved position if it is valid, and at the default place otherwise. Using the default place this way SHALL NOT change the saved position.

#### Scenario: Monitor no longer there
- **WHEN** the saved position is on a monitor that is not active
- **THEN** the pet appears in the bottom right corner of the primary monitor

#### Scenario: Still valid
- **WHEN** the saved position is on an active monitor, also with negative coordinates
- **THEN** the pet appears exactly there

### Requirement: Monitor changes while running
When a monitor is removed, added, moved or made primary, or its resolution, scale or work area changes, Botcito SHALL check the resting pet within 2 seconds after the layout stops changing. If the saved position is valid the pet SHALL be there, and otherwise at the default place. The move SHALL NOT take focus from other windows. While no monitor is active, Botcito SHALL wait without moving the pet.

#### Scenario: Monitor unplugged
- **WHEN** the pet rests on a monitor and it is unplugged
- **THEN** the pet appears in the default place within 2 seconds, with no restart

#### Scenario: Change elsewhere
- **WHEN** another monitor is added and the saved position is still valid
- **THEN** the pet does not move

#### Scenario: Fullscreen app changes the resolution
- **WHEN** a fullscreen game lowers the resolution and restores it when it closes
- **THEN** the pet stays reachable meanwhile, the game keeps the focus, and the pet ends at its saved position

### Requirement: Saved position survives a missing monitor
Moving the pet to the default place because of the monitors SHALL NOT overwrite the saved position. When that position becomes valid again, the pet SHALL go back to it. If the user places the pet somewhere else meanwhile, the new place SHALL become the saved position. Opening and closing the chat without moving it SHALL NOT count as placing the pet.

#### Scenario: Laptop docked again
- **WHEN** the pet's monitor disappears, the pet waits in the default place, and the monitor returns in the same arrangement
- **THEN** the pet goes back to where it was

#### Scenario: Restarted while undocked
- **WHEN** Botcito is closed and started again while the monitor is missing, and the monitor returns later
- **THEN** the pet goes back to its saved position

#### Scenario: User moved it meanwhile
- **WHEN** the user drags the pet while the monitor is missing, and the monitor returns
- **THEN** the pet stays where the user dragged it

#### Scenario: Chat used while undocked
- **WHEN** the user opens and closes the chat without moving it while the monitor is missing
- **THEN** the old position is still saved and the pet goes back when the monitor returns

### Requirement: Monitor changes while the pet is busy
If the layout changes during a throw, stalked mode or the walk home, that action SHALL end and the pet SHALL be placed by the same rule as a resting pet. If it changes during a drag, the pet SHALL keep following the mouse and be checked when dropped.

#### Scenario: Unplugged during a flight
- **WHEN** a monitor is unplugged while the pet is in the air
- **THEN** the flight ends and the pet is visible at its saved position or in the default place

#### Scenario: Home disappears during the walk
- **WHEN** the pet is walking home and the monitor with its home is unplugged
- **THEN** it stops walking and appears in the default place

### Requirement: Placing the pet off screen
When the user drops the pet, closes a chat they moved, or changes the pet's size, and the resulting position is not valid, the pet SHALL move to the nearest position where its body is fully inside a work area, and that position SHALL be saved.

#### Scenario: Chat dragged down and closed
- **WHEN** the user drags the chat until the pet is below the screen and closes the chat
- **THEN** the pet appears fully visible at the nearest place, not below the screen

#### Scenario: Partly hidden on purpose
- **WHEN** the user drops the pet with 40% of its body visible at the edge of the screen
- **THEN** the pet stays there

### Requirement: Bring the pet back
The tray menu SHALL have an item that takes the pet to the default place, with its text in every locale. It SHALL work while the pet rests, sleeps, flies, escapes or walks home, ending that action. With the chat open, the chat SHALL move with the pet, keeping its conversation and draft. Afterwards the pet SHALL have no saved position, so it follows the default place until the user moves it.

#### Scenario: Pet on a screen that is switched off
- **WHEN** the pet is on a monitor that Windows still reports as active but is off, and the user chooses the tray item
- **THEN** the pet appears in the bottom right corner of the primary monitor

#### Scenario: During a flight
- **WHEN** the user chooses the tray item while the pet is in the air
- **THEN** the flight ends and the pet appears in the default place

### Requirement: Chat window when monitors change
When the layout changes while the chat is open and the pet in it is no longer in a valid position, or the chat's top bar can't be reached, the chat SHALL move and shrink to fit around the place where the pet should be. The conversation, the draft text and a running reply SHALL be kept. An open chat SHALL NOT move just because a monitor returned: the pet SHALL go back to its saved position after the chat closes. Restoring a minimized chat SHALL fit it to the monitor the pet is on.

#### Scenario: Chat on the unplugged monitor
- **WHEN** the chat is open with a draft on a monitor that is unplugged
- **THEN** the chat appears on the primary monitor with the same conversation and draft

#### Scenario: Minimized chat
- **WHEN** the chat was minimized, its monitor was unplugged and the user restores it
- **THEN** it opens around the pet, inside the pet's monitor
