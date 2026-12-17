# Spec Delta

## Purpose

Defines what happens while an interaction runs: what the plugin decides, what Botcito always keeps, and what happens when a plugin fails.

## ADDED Requirements

### Requirement: A plugin only computes and draws
A plugin SHALL receive the assistant's shape and place, the monitors, the cursor, whether the button and the keys are held, and its settings. It SHALL return where the assistant goes, which animation it plays, what to draw, and when it ends. It SHALL NOT have access to files, the network, the keyboard, other programs or Botcito's memory.

#### Scenario: Plugin that asks for more
- **WHEN** a plugin's code asks for any function from outside
- **THEN** Botcito refuses to load it

### Requirement: The assistant is always on screen
Whatever a plugin returns, the assistant SHALL be drawn opaque, in its real size and inside the area allowed by the range setting. The only exception SHALL be while the button that started the interaction is still held, when it may follow the mouse outside that area. At the end, its place, and the point it walks to, SHALL follow the same rules as after a drag.

#### Scenario: Plugin sends it away
- **WHEN** a plugin returns a position far outside every monitor
- **THEN** the assistant is shown at the nearest allowed place

#### Scenario: Plugin does not draw it
- **WHEN** a plugin's drawing does not include the assistant
- **THEN** the assistant is drawn anyway

#### Scenario: Ends outside
- **WHEN** an interaction ends while the assistant is held below the screen
- **THEN** it appears at the nearest visible place

### Requirement: The user can always end it
A press on the assistant SHALL grab it and end the interaction. A plugin SHALL be able to delay this for at most the first second. "Bring back" in the tray and a change of the monitors SHALL end it as specified in `pet-placement`. An interaction in which the assistant does not move for 30 seconds with no button held SHALL end where it is.

#### Scenario: Plugin that never ends
- **WHEN** a plugin moves the assistant forever and the user presses on it after the first second
- **THEN** the assistant follows the mouse as a normal drag

#### Scenario: Plugin that does nothing
- **WHEN** a plugin never moves the assistant and never ends
- **THEN** after 30 seconds the assistant is resting normally

### Requirement: A failing plugin does not affect Botcito
Each call to a plugin SHALL have a limit of work and memory. When a plugin fails, exceeds a limit or returns something that is not valid, the interaction SHALL end with the assistant at its last valid place, and Botcito SHALL keep running. The tab SHALL show the reason and a button to try again, and the plugin SHALL NOT start until then, until its files change or until a restart.

#### Scenario: Endless loop
- **WHEN** a plugin enters an endless loop
- **THEN** Botcito stops it in a fraction of a second, the assistant stays visible, and the chat and the tray work

#### Scenario: Crash
- **WHEN** a plugin's code fails in the middle of a flight
- **THEN** the assistant rests where it was, and the tab shows that the plugin failed

### Requirement: Same behaviour as before
The slingshot and "Agarrame si podés" SHALL play as they did before becoming plugins: start, aiming, flight, bounces, smoke, sparks, propulsion, escape distance and speed, crossing monitors, grabbing, ending and walking home. For the same starting point, settings, random seed and mouse movements, the plugins SHALL give the same positions, animations, drawing and ending that the code inside the app gave before the move.

#### Scenario: Recorded runs
- **WHEN** the recorded scripts of both modes are replayed through the plugins
- **THEN** every step is the same as in the recording

#### Scenario: Keys released while aiming
- **WHEN** the user releases the keys while still pulling the slingshot
- **THEN** the shot is cancelled, as before

### Requirement: Smooth enough
With the bundled plugins, an interaction SHALL draw at least 55 frames per second over two Full HD monitors on the owner's computer, as before this change.

#### Scenario: Throw over both monitors
- **WHEN** the frame rate of a throw is measured with the plugin
- **THEN** it is at least 55 frames per second, also while aiming with the trajectory on
