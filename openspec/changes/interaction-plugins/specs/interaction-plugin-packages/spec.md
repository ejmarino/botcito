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
- **WHEN** an enabled plugin declares a number from 1 to 5 and an on/off setting
- **THEN** the tab shows both under the plugin with their names, and the plugin receives the chosen values at the next start

#### Scenario: Value out of range
- **WHEN** a new version of a plugin allows at most 3 and the saved value is 5
- **THEN** the default is used

### Requirement: Declared animation actions
A plugin SHALL be able to declare animation actions with their default recipes. An assistant's `animations.json` SHALL override them by name, like any other action. Existing files that use the `slingshot_*` and `stalked_*` names SHALL keep working without changes.

#### Scenario: Assistant with its own flight
- **WHEN** an assistant's file defines `slingshot_flight_right`
- **THEN** the slingshot shows those frames

### Requirement: Plugins that can't be used
A plugin SHALL be listed with the reason and SHALL NOT be usable when its manifest is not valid, its code is missing or not valid, it was made for an interface version Botcito does not support, or it asks for access to anything outside. One bad plugin SHALL NOT affect the others. The reasons SHALL come from the locale files.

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

### Requirement: External plugins are enabled by the user
An external plugin SHALL be off when found, and its code SHALL NOT be loaded until the user enables it. Enabling SHALL show its author, its folder and what it can and can't do, and SHALL ask for confirmation. If its files change afterwards, it SHALL be off again and the tab SHALL say that it changed. The user SHALL be able to turn it off at any time.

#### Scenario: Found but not enabled
- **WHEN** a new external plugin is in the folder
- **THEN** the tab shows it as off, and the right-button list does not include it

#### Scenario: Changed files
- **WHEN** the files of an enabled plugin are replaced
- **THEN** it is off, and the tab says that it changed and offers to enable it again

### Requirement: Bundled plugins are built apart
The slingshot and "Agarrame si podés" SHALL be separate crates in the repo's workspace, SHALL be built separately from the program, and SHALL be found like any other plugin. The program SHALL NOT contain their code or name them in its own code, except to choose the default one and to convert old settings. The build script and the installer SHALL put them in place.

#### Scenario: Installed
- **WHEN** the user installs Botcito
- **THEN** both interactions are listed as bundled and work without enabling anything

#### Scenario: One removed
- **WHEN** the folder of one bundled plugin is deleted
- **THEN** Botcito starts and the other one works
