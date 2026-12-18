# Spec Delta

## Purpose

Defines what an interaction plugin is on disk, where Botcito finds it, which ones it accepts, and how the user stays in control of those that come from outside.

## ADDED Requirements

### Requirement: Plugin folder
A plugin SHALL be a folder with a `plugin.json` and a `plugin.wasm`. Botcito SHALL look for them in the direct subfolders of `action-plugins` next to the program, and of `%APPDATA%\botcito\action-plugins`. Both places SHALL go through the same code to be read, shown and run. The folders SHALL be read again at startup, when the tab opens and when the list opens, without restarting.

#### Scenario: New plugin
- **WHEN** the user copies a valid plugin folder to `%APPDATA%\botcito\action-plugins` and opens the tab
- **THEN** the plugin is listed as external

#### Scenario: No plugins at all
- **WHEN** neither folder has plugins
- **THEN** Botcito works without interactions, and the tab says which folders it looked in

### Requirement: Manifest
`plugin.json` SHALL give the interface version, id, author, version and name, at least in English, and may give the name in other languages, a description, settings and animation actions. Botcito SHALL show the texts in the language of the UI, falling back to English. Bundled plugins SHALL have every text in every language of Botcito.

#### Scenario: Language change
- **WHEN** the user changes the language to Spanish
- **THEN** the tab and the list show the plugin's names and settings in Spanish

#### Scenario: Missing language
- **WHEN** an external plugin has no Spanish name and the UI is in Spanish
- **THEN** its English name is shown

### Requirement: Declared settings
A plugin SHALL be able to declare settings of three types: on/off, one of several options, and a number with limits, step and unit. The tab SHALL show them without code specific to any plugin, and Botcito SHALL save the values for each plugin. A saved value that does not fit the declaration SHALL be replaced by the default.

#### Scenario: Plugin with settings
- **WHEN** a plugin declares a number from 1 to 5 and an on/off setting
- **THEN** the tab shows both under the plugin with their names, and the plugin receives the chosen values at the next start

#### Scenario: Value out of range
- **WHEN** a new version of a plugin allows at most 3 and the saved value is 5
- **THEN** the default is used

### Requirement: Declared animation actions
A plugin SHALL be able to declare animation actions with their default recipes. An assistant's `animations.json` SHALL override them by name, like any other action. Existing files that use the `slingshot_*` and `stalked_*` names SHALL keep working without changes. Finding or removing a plugin SHALL NOT count as a change of the assistant's original animations.

#### Scenario: Copy of the animations
- **WHEN** an external plugin with its own action is installed and the user presses "Edit animations" for the first time
- **THEN** the file includes that action with the plugin's frames

#### Scenario: Assistant with its own flight
- **WHEN** an assistant's file defines `slingshot_flight_right`
- **THEN** the slingshot shows those frames

### Requirement: Plugins that can't be used
A plugin SHALL be listed with the reason and SHALL NOT be usable when its manifest is not valid, its code is missing or not valid, it declares an animation action that is already in use with other frames, it was made for an interface version Botcito does not support, or it asks for access to anything outside. One bad plugin SHALL NOT affect the others. The reasons SHALL come from the locale files.

#### Scenario: Newer interface
- **WHEN** a plugin needs interface version 2 and Botcito supports only 1
- **THEN** it is listed as needing a newer Botcito and can't be chosen

#### Scenario: Broken file
- **WHEN** a plugin's `plugin.wasm` is cut short
- **THEN** it is listed with the reason, and the other plugins work

### Requirement: Duplicated ids
When two plugins have the same id, the one found first SHALL be used, bundled before external, and the other SHALL be listed as a duplicate. An external plugin SHALL NOT be able to replace a bundled one.

#### Scenario: External slingshot
- **WHEN** an external plugin has the id `slingshot`
- **THEN** the bundled one is used, and the external one is listed as a duplicate

### Requirement: External plugins are available when found
An external plugin that is valid SHALL be available as soon as it is found, without asking. The tab SHALL mark it as external and show its author. Finding it SHALL NOT change the active interaction.

#### Scenario: New external plugin
- **WHEN** a valid plugin is copied to the user's folder and the right-button list opens
- **THEN** the list includes it, and the active interaction is the same as before

#### Scenario: Chosen
- **WHEN** the user chooses it in the list or in the tab
- **THEN** it becomes the active interaction, with no other question

### Requirement: A plugin under development
When the files of the active plugin change, the next start SHALL use the new ones, without restarting Botcito or opening Options.

#### Scenario: Copied again
- **WHEN** the author copies a new build over the active plugin and starts it
- **THEN** the new build runs, also if the previous one had failed

### Requirement: Bundled plugins are built apart
The slingshot and "Agarrame si podés" SHALL be separate crates in the repo's workspace, SHALL be built separately from the program, and SHALL be found like any other plugin. The program SHALL NOT contain their code or name them in its own code, except to choose the default one and to convert old settings. The build script and the installer SHALL put them in place.

#### Scenario: Installed
- **WHEN** the user installs Botcito
- **THEN** both interactions are listed as bundled and work

#### Scenario: One removed
- **WHEN** the folder of one bundled plugin is deleted
- **THEN** Botcito starts and the other one works
