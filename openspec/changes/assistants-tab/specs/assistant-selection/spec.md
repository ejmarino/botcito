# Spec Delta

## Purpose

Defines how assistants (codex-pet packages) are found, listed and chosen in their own Options tab, with the bundled ones treated like any other.

## ADDED Requirements

### Requirement: Assistants tab
Options SHALL have a "General" tab and an "Assistants" tab ("Asistentes" in Spanish). The Assistants tab SHALL hold the list of assistants, the button to import one, the assistants folder, and the animations, personality, "what to remember" and memory of the selected assistant. Under a heading that says they apply to all assistants, it SHALL also hold size, fall asleep after, wake up on its own, follow the mouse, blink, idle mode, drag animation speed and shadow. Those settings SHALL be the value for every assistant whose `animations.json` does not set its own. All other settings SHALL stay in General.

#### Scenario: Settings of the selected assistant
- **WHEN** the user selects Gesia in the list
- **THEN** the tab shows Gesia's animations, personality, "what to remember" and memory

#### Scenario: Shared setting
- **WHEN** the user sets the size to 80% and selects another assistant, and neither has a size of its own
- **THEN** the size is still 80%

#### Scenario: Text not saved yet
- **WHEN** the user types a personality for Otto without saving, selects Gesia and goes back to Otto
- **THEN** the text typed for Otto is still there, marked as not saved

### Requirement: Visible name
Every visible text SHALL say "assistant" in English and "asistente" in Spanish instead of "pet" and "mascota": Options, About, the tray, messages and the base text given to Claude. "codex-pet" SHALL stay where it names the format. Settings keys, folder names and file formats SHALL NOT be renamed.

#### Scenario: No leftover text
- **WHEN** the locale files are checked
- **THEN** no visible text calls the character "pet" or "mascota"

#### Scenario: Existing data
- **WHEN** a user with a saved personality and memory updates Botcito
- **THEN** the same assistant is selected, with the same personality and memory

### Requirement: One list with two origins
The list SHALL show every assistant in the app's own `pets` folder and in the user's assistants folder, with its name and where it comes from. An assistant SHALL be a direct subfolder with a `pet.json`. Bundled assistants SHALL be loaded by the same code as the others, and there SHALL NOT be a button or a list in the code for any particular one. Choosing an entry SHALL switch to it at once.

#### Scenario: Default folders
- **WHEN** Botcito has default settings and `%USERPROFILE%\.codex\pets` contains one valid assistant
- **THEN** the list shows Otto, Gesia and that assistant

#### Scenario: A new bundled assistant
- **WHEN** a folder with a valid assistant is added to `assets/pets` and Botcito is built
- **THEN** it appears in the list without any change in the code

### Requirement: Assistants folder setting
The user's folder SHALL be `%USERPROFILE%\.codex\pets` by default, and the tab SHALL let the user choose another one and go back to the default. If the chosen folder is itself an assistant, Botcito SHALL keep the previous folder and say that the folder containing it is needed. Botcito SHALL only write in this folder to import an assistant.

#### Scenario: Another folder
- **WHEN** the user chooses a folder with two assistants
- **THEN** the list shows the bundled ones and those two

#### Scenario: Missing or empty folder
- **WHEN** the folder does not exist or has no assistants
- **THEN** the list shows the bundled ones, and a line says that none were found in that folder

#### Scenario: Folder of one assistant
- **WHEN** the user chooses a folder that has a `pet.json` in it
- **THEN** the setting does not change, and a line asks for the folder that contains it

### Requirement: Same id more than once
When several assistants have the same id, all of them SHALL be listed and each one SHALL be choosable, with its origin and folder name to tell them apart. The tab SHALL say that they share personality, memory and animation changes.

#### Scenario: Another Otto
- **WHEN** the user's folder contains an assistant whose id is `otto`
- **THEN** the list shows both, choosing one loads that folder's pictures, and both use the same personality and memory

### Requirement: Broken assistants
An assistant whose `pet.json` is not valid or whose spritesheet is missing SHALL be listed dimmed with the reason, and SHALL NOT be choosable. If an assistant fails while loading, the current one SHALL stay and the reason SHALL be shown. A broken assistant SHALL NOT hide the others. The reasons SHALL come from the locale files.

#### Scenario: Bad pet.json
- **WHEN** one folder has a `pet.json` that is not valid JSON
- **THEN** that entry is dimmed with the reason, and the others can be chosen

#### Scenario: Bad picture
- **WHEN** the user chooses an assistant whose spritesheet has the wrong size
- **THEN** the current assistant stays on the screen and the tab says why

### Requirement: The selected assistant disappears
If the selected assistant can't be loaded at startup or on reload, Botcito SHALL show the default assistant, say which one is missing, and keep the choice in the settings. When it can be loaded again, at the next start, reload or refresh of the list, Botcito SHALL go back to it, unless the user chose another one meanwhile. While Botcito runs, deleting the folder SHALL NOT affect the assistant on the screen.

#### Scenario: Folder missing at startup
- **WHEN** Botcito starts and the folder of the selected assistant is not there
- **THEN** the default assistant appears, Options names the missing one, and `config.json` still points to it

#### Scenario: It comes back
- **WHEN** the folder is there again at the next start
- **THEN** the selected assistant appears, with nothing to choose again

#### Scenario: Nothing can be loaded
- **WHEN** the app's own `pets` folder is missing too
- **THEN** Botcito shows its built-in copy of the default assistant

### Requirement: Refreshing the list
The list SHALL be read again when Options opens, when the list is opened, when the folder setting changes and on reload. Reading it SHALL NOT block the pet or the window.

#### Scenario: Assistant installed while Options is open
- **WHEN** the user copies a new assistant to the folder and opens the list
- **THEN** the new assistant is there

### Requirement: Selection from earlier versions
Settings files from before this change SHALL select the same assistant. An assistant chosen earlier from a folder outside both origins SHALL be loaded and listed as being in another folder while it is selected.

#### Scenario: Chosen from another folder
- **WHEN** the old settings point to `D:\pets\mine`
- **THEN** that assistant is loaded, and the list shows it as selected, in another folder

### Requirement: Following the mouse needs look poses
An assistant without the 16 look poses of codex-pet v2 SHALL NOT follow the mouse, however it was installed. While one is selected, the tab SHALL show that setting as off and not available, with the reason, and SHALL NOT change the saved value.

#### Scenario: v1 assistant
- **WHEN** the setting is on and the user selects a v1 assistant
- **THEN** the assistant does not follow the mouse, and the tab shows the setting off and dimmed, with the reason

#### Scenario: Back to v2
- **WHEN** the user then selects a v2 assistant
- **THEN** the setting is on and the assistant follows the mouse
