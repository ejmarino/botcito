# Spec Delta

## Purpose

Lets the user change how the selected assistant animates each action by editing a file in their own editor, without touching the original, without losing later improvements, and with a way back.

## ADDED Requirements

### Requirement: Edit animations
The Assistants tab SHALL have a button that opens `%APPDATA%\botcito\pets\<id>\animations.json` of the selected assistant with the program Windows uses for `.json` files. The tab SHALL show the path and SHALL have a button that opens its folder.

#### Scenario: Open the file
- **WHEN** the user presses the button and the file exists
- **THEN** it opens in the associated program, with its contents as the user left them

#### Scenario: No program for .json
- **WHEN** no program is associated with `.json`
- **THEN** Windows' "Open with" dialog appears, and if it can't be shown the tab shows the error

### Requirement: Create the file when it is missing
If the user has no file for the assistant, the button SHALL create it before opening it. It SHALL have every action: those of the assistant's own `animations.json` with the same values, and the others, or all of them if it ships without a file or its own is broken, with the recipe in use. Botcito SHALL NOT create the file until the user presses the button, and SHALL NEVER write in the assistant's own folder.

#### Scenario: Assistant with its own animations
- **WHEN** the user edits Otto's animations for the first time
- **THEN** the opened file has the same value as Otto's own for every action, and Otto's own does not change

#### Scenario: Assistant without animations
- **WHEN** the user edits an assistant that has no `animations.json`
- **THEN** the opened file lists every action with its default recipe, loads without warnings, and the assistant animates as before

### Requirement: Only changed actions override
When Botcito creates the file, it SHALL also keep a copy of the original as it was then. An action in the user's file SHALL override the original only if it is different from that copy. Any other action SHALL use the current original, or the current default if the original does not define it. A user file without such a copy SHALL override with every action it lists.

#### Scenario: Improvement in a later version
- **WHEN** the user changed only `sleep`, and a later version changes `sleep` and `blink` in the original
- **THEN** the assistant uses the user's `sleep` and the new `blink`

#### Scenario: Only spacing changed
- **WHEN** the user's editor reformats the file without changing any value
- **THEN** no action counts as changed

#### Scenario: File made by hand before this change
- **WHEN** the user already had an `animations.json` with `sleep` and `wave`
- **THEN** both override the original, as before

#### Scenario: Never edited
- **WHEN** the user's file is the same as the copy, the original has changed, and the user presses the edit button
- **THEN** the opened file has the current original

### Requirement: Apply on save
When the user saves the file of the assistant on the screen, Botcito SHALL apply it within 3 seconds, with no button and no restart. It SHALL NOT move the assistant, make it wave, or affect a conversation. During a throw or an escape, the new recipes SHALL apply when it ends. A "Reload assistant" button SHALL remain, to reload the whole package.

#### Scenario: Tuning a timing
- **WHEN** the user changes the frame times of `sleep` and saves while the assistant sleeps
- **THEN** it goes on sleeping in the same place with the new times

#### Scenario: Chat open
- **WHEN** the user changes `chat_typing` and saves while the chat is open
- **THEN** the conversation and the draft stay, and the new frames are used

### Requirement: Show problems
The tab SHALL list the problems found in the assistant's animation files, under the animation buttons, in the language of the UI. Each one SHALL name the file, the action and the reason, and a file that is not valid JSON SHALL show the line and the column. A problem SHALL never stop the assistant from being shown: what is wrong SHALL be skipped and the original used instead. The list SHALL update after each save.

#### Scenario: Missing comma
- **WHEN** the user saves a file with a missing comma
- **THEN** the assistant uses the original animations, and the tab shows the line and the column

#### Scenario: One wrong action
- **WHEN** one action names a frame that does not exist
- **THEN** only that action uses the original, and the tab names the action and the frame

#### Scenario: Fixed
- **WHEN** the user fixes the file and saves
- **THEN** the changes apply and the problem disappears from the tab

### Requirement: Restore the original
The tab SHALL have a "Restore original" button ("Restablecer" in Spanish), enabled only when the user has a file for the assistant. It SHALL ask for confirmation in the tab. Once confirmed, the user's file SHALL be kept as a backup in the same folder, with the latest 5 kept, and the original animations SHALL apply at once. Personality and memory SHALL NOT change.

#### Scenario: Confirmed
- **WHEN** the user presses the button and confirms
- **THEN** the assistant uses its original animations, and the edits are in `animations.json.bak1`

#### Scenario: Cancelled
- **WHEN** the user presses the button and cancels
- **THEN** nothing changes
