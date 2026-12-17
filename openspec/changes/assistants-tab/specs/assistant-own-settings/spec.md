# Spec Delta

## Purpose

Lets one assistant have its own size, sleep, blinking and the other shared settings, in the same file as its animations, while Options keeps the general value.

## ADDED Requirements

### Requirement: Settings in the animations file
`animations.json` SHALL accept an optional `settings` object with `size`, `sleep_after_minutes`, `auto_wake_minutes`, `follow_mouse`, `blink_every_seconds`, `idle_mode`, `drag_max_fps` and `shadow`, with the same limits as in Options. Files without it SHALL work as before, and a file SHALL be allowed to have only settings. Names that start with `_` inside the object SHALL be ignored without a warning.

#### Scenario: Own size
- **WHEN** Gesia's user file has `"size": 120` and the size in Options is 70%
- **THEN** Gesia is shown at 120%, and Otto at 70%

#### Scenario: Old file
- **WHEN** the file has no `settings`
- **THEN** every setting is the one in Options

### Requirement: Order of the sources
For each setting on its own, the user's file SHALL win over the assistant's own file, and that one over Options. A setting that is missing, `null` or wrong SHALL use the next source.

#### Scenario: Three sources
- **WHEN** the assistant's file says `"size": 90, "shadow": false`, and the user's says `"size": 120, "shadow": null`
- **THEN** the size is 120% and there is no shadow

### Requirement: The copy shows them without pinning them
The file that Botcito creates for the user SHALL list every setting, each one as `null` or with the assistant's own value, and a help text in the language of the UI with the values each one takes and the meaning of `null`. The values of Options SHALL NOT be written in it. An assistant's own value that the user did not change SHALL follow the assistant's file, as actions do.

#### Scenario: Only opened
- **WHEN** the user opens the file for the first time, saves it without changes, and then changes the size in Options
- **THEN** the assistant takes the new size

#### Scenario: The assistant changes its own value
- **WHEN** an assistant ships `"size": 90`, the user edits only an animation, and a later version ships `"size": 100`
- **THEN** its size is 100%

### Requirement: Wrong values
A wrong value or an unknown name SHALL be skipped alone and listed with the other problems. For a wrong value, the problem SHALL name the setting and the values it takes. The rest of the file SHALL apply.

#### Scenario: Out of range
- **WHEN** the user's file says `"size": 900, "shadow": false`
- **THEN** the size is the one of the next source, there is no shadow, and the tab says that `size` must be from 30 to 200

### Requirement: Shown in the tab
While a setting comes from a file, the tab SHALL show the value in use and whether it comes from the user's file or the assistant's, and its control SHALL NOT be available. Botcito SHALL NOT write a value chosen in the tab into the user's file, and the general value SHALL stay saved.

#### Scenario: Size from the file
- **WHEN** the selected assistant has `"size": 120` in the user's file
- **THEN** the tab shows 120%, says that it is set in the user's animations file, and the buttons do nothing

#### Scenario: Selecting another one
- **WHEN** the user selects an assistant without its own size
- **THEN** the tab shows the general size and the buttons work

### Requirement: Applied on save
Settings SHALL apply when the file is saved, like the animations. When the size changes, the assistant SHALL keep its feet in place if it can still be seen there, and SHALL always end in a place where it can be seen. With the chat open, the conversation and the draft SHALL stay. While it is being dragged, thrown, escaping or walking home, the change SHALL wait until it ends.

#### Scenario: Bigger next to the edge
- **WHEN** the assistant rests in a corner of the screen and the user saves a bigger size
- **THEN** it changes on the screen without a restart, and can still be seen and grabbed

#### Scenario: Chat open
- **WHEN** the user saves another size while the chat is open with a draft
- **THEN** the assistant changes size inside the chat window, and the draft is still there
