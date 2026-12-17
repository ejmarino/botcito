# Spec Delta

## Purpose

Lets every pet carry its own animation recipes in an optional file, so any pet can be tuned (rows, frames, timings, loops) without changing Botcito's code, with safe built-in defaults that reproduce Botcito's behaviour.

## ADDED Requirements

### Requirement: Optional recipe file
The system SHALL read an optional `botcito-animations.json` from the pet package folder (next to `pet.json`) and from the pet's user data folder (`%APPDATA%\botcito\pets\<id>\`). The system SHALL NOT write either file, and SHALL NOT require any change to `pet.json`, the spritesheet or the codex-pet format. The bundled Otto and Gesia SHALL ship a recipe file that lists every action.

#### Scenario: Pet without a recipe file
- **WHEN** a pet package has no `botcito-animations.json` and its user data folder has none either
- **THEN** the pet animates exactly as before this change

#### Scenario: Bundled pet file
- **WHEN** Botcito loads the bundled Otto
- **THEN** its embedded recipe file loads with no warnings and gives the same animations as the built-in defaults

### Requirement: Recipe schema
A recipe file SHALL have `"version": 1` and an `actions` object keyed by action name. Each recipe SHALL name a row, as a number from 0 to 10 or a codex-pet state name (`idle`, `running-right`, `running-left`, `waving`, `jumping`, `failed`, `waiting`, `running`, `review`). It SHALL list its frames in order as `[column, milliseconds]`, in an `intro` played once, a `loop` repeated while the action lasts, and an `outro` played once when the action is asked to end. A recipe without a loop SHALL end after its frames, unless `hold` is true, in which case its last frame SHALL stay until the action changes. For speed-driven actions, only the order of the frames SHALL be used. The `gaze` action SHALL instead take a turning step time and the frame shown in the deadzone.

#### Scenario: Intro then loop
- **WHEN** the `sleep` recipe has intro `[[0, 500]]` and loop `[[3, 1200], [4, 1200]]`
- **THEN** the sleeping pet shows column 0 for 500 ms and then alternates columns 3 and 4 every 1200 ms

#### Scenario: Hold
- **WHEN** a recipe has only `intro: [[5, 700]]` and `hold: true`
- **THEN** column 5 stays on screen until the pet's action changes

### Requirement: Every action has a recipe
The system SHALL drive every animation it plays from a recipe, with these actions:

- `rest` and `blink`;
- `wave` and `wake`;
- `fall_asleep`, `sleep` and `stir`;
- `drag_right`, `drag_left`, `walk_right` and `walk_left`;
- `gaze`;
- `chat_typing`, `chat_running` and `chat_failed` (chat idle uses `rest` and `blink`);
- `slingshot_aim`, `slingshot_flight_right`, `slingshot_flight_left` and `slingshot_landed`;
- `stalked_annoyed`, `stalked_escape_right` and `stalked_escape_left`.

#### Scenario: Retuning one action
- **WHEN** a pet's file sets `"blink": { "row": "idle", "intro": [[0, 400], [2, 200], [0, 400]] }`
- **THEN** that pet blinks with those three frames and every other action keeps its default

### Requirement: Built-in defaults
Each action SHALL have a built-in default recipe that reproduces Botcito's behaviour before this change, except for `chat_typing` (see "Typing in the chat"). The defaults use the codex-pet guide's timings where the guide gives them, and Botcito's own timings elsewhere. For `fall_asleep`, `sleep` and `stir`, the default SHALL use the waiting row for pets with the v2 look poses and the failed row for pets without them.

#### Scenario: v1 pet sleep default
- **WHEN** a v1 pet with no recipe file falls asleep
- **THEN** it uses the failed row as before this change

### Requirement: Layering
For each action, the system SHALL use the first valid recipe from: the user data file, then the package file, then the built-in default. A file SHALL override only the actions it lists.

#### Scenario: User file overrides the package
- **WHEN** the package file and the user file both define `sleep`
- **THEN** the user file's `sleep` is used, and the package file's other actions still apply

### Requirement: Safe fallback
The system SHALL never fail to load a pet or crash because of a recipe file. A missing file SHALL be skipped silently. An unreadable file, invalid JSON or an unsupported version SHALL skip that whole file with a warning. A recipe SHALL be rejected with a warning, and the next source used for that action, when any of these is true:

- the action name is unknown;
- a field is unknown or has the wrong type;
- the row is unknown;
- a frame names a column the sheet does not have drawn in that row;
- a duration is outside 16 to 60000 ms;
- it has no frames;
- it uses a field its action does not support.

The warnings SHALL be shown in Options for the current pet.

#### Scenario: Frame not in the sheet
- **WHEN** a recipe for `sleep` names column 7 of the waiting row, which has 6 drawn frames
- **THEN** that recipe is rejected, the next source's `sleep` is used, and Options shows a warning naming the file, the action and the column

#### Scenario: Broken JSON
- **WHEN** the package's `botcito-animations.json` is not valid JSON
- **THEN** the pet loads with the user file's recipes (if any) and the defaults, and Options shows one warning for that file

### Requirement: Typing in the chat
While the user types in the chat, the default `chat_typing` recipe SHALL loop the first frames of the review row, where the pet takes notes: columns 0, 1, 2, 1 at 150 ms each. When the user stops typing and the 3-second hold ends, the pet SHALL play the rest of the review row once (columns 3, 4, 5 at 150, 150 and 280 ms) and then show idle. If the user types again during that ending, the pet SHALL go back to the note-taking loop. Sending a message SHALL show the running row at once, without the ending.

#### Scenario: Typing
- **WHEN** the user types in the chat input for 5 seconds
- **THEN** the pet loops review columns 0, 1, 2, 1 and never shows columns 3-5 meanwhile

#### Scenario: Stops typing
- **WHEN** the user stops typing and waits
- **THEN** 3 seconds after the last keystroke the pet plays review columns 3, 4, 5 once and then shows idle

#### Scenario: Sends right away
- **WHEN** the user types and presses Enter to send
- **THEN** the pet shows the running row at once

### Requirement: Reload pet
Options SHALL have a "Reload pet" button, with its text in every locale. It SHALL reload the current pet's package, spritesheet and recipe files and apply them without restarting Botcito.

#### Scenario: Tuning a timing
- **WHEN** the owner edits the `sleep` loop in the user recipe file and presses "Reload pet"
- **THEN** the pet uses the new timings from then on, without a restart
