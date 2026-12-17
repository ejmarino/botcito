# Spec Delta

## Purpose

Lets the user install an assistant from a zip file, with everything checked first, nothing lost, and no trust in what the zip contains.

## ADDED Requirements

### Requirement: Import a zip
The Assistants tab SHALL have an "Import zip..." button ("Importar zip..." in Spanish) that asks for a `.zip` file. If the package is correct, Botcito SHALL install it in the user's assistants folder, creating that folder if it is missing, in a subfolder named after the id. The assistant SHALL then be in the list and be the selected one. `pet.json` and its spritesheet SHALL be accepted at the root of the zip or inside any folder of it.

#### Scenario: Files at the root
- **WHEN** the user imports a zip with `pet.json` and `spritesheet.webp` at the root, with id `luna`
- **THEN** they are installed in `<assistants folder>\luna`, and Luna is on the screen and selected in the list

#### Scenario: Files inside a folder
- **WHEN** the same files are in `things/luna-v3/` inside the zip
- **THEN** the result is the same, also in `<assistants folder>\luna`

#### Scenario: The assistants folder does not exist
- **WHEN** the user imports a correct zip and the folder of the setting does not exist
- **THEN** Botcito creates it and installs the assistant

### Requirement: Check before installing
Before writing an assistant, Botcito SHALL check that the zip has exactly one `pet.json`, that it is valid and has an id, that the spritesheet it names is in the zip, and that the picture is a codex-pet v1 (1536 x 1872) or v2 (1536 x 2288 with its 16 look poses) with at least one frame in each standard row. If anything is wrong, Botcito SHALL install nothing, SHALL keep the current assistant, and SHALL say in the tab what is wrong, in the language of the UI.

#### Scenario: No spritesheet
- **WHEN** `pet.json` names `sheet.webp` and the zip does not have it
- **THEN** nothing is installed and the tab says that `sheet.webp` is missing

#### Scenario: Wrong size
- **WHEN** the picture is 1024 x 1024
- **THEN** nothing is installed and the tab shows its size and the two correct ones

#### Scenario: Two assistants in one zip
- **WHEN** the zip has two files named `pet.json`
- **THEN** nothing is installed and the tab says that a zip must have only one assistant

#### Scenario: v1 assistant
- **WHEN** the picture is a correct v1
- **THEN** it is installed, and following the mouse is not available for it

### Requirement: Ask before replacing
If the user's folder already has an assistant with that id, or a folder with that name, Botcito SHALL ask in the tab before replacing it, and SHALL name the folder. Once confirmed, the old folder SHALL be kept whole in `.botcito-backups` inside the assistants folder. Botcito SHALL NOT delete those backups. The user's data in `%APPDATA%\botcito\pets\<id>` SHALL NOT change. An id that only a bundled assistant has SHALL NOT ask: both are listed, as any repeated id.

#### Scenario: Replace
- **WHEN** the user's folder has `luna`, the user imports another Luna and confirms
- **THEN** the new one is installed and selected, the old folder is in `.botcito-backups`, and the personality, memory and animation edits are the same as before

#### Scenario: Cancel
- **WHEN** the user cancels
- **THEN** nothing changes

#### Scenario: Same id as a bundled one
- **WHEN** the user imports a zip with the id `otto` and their folder has no such id
- **THEN** it is installed without asking, and the list shows both

### Requirement: The zip is not trusted
Botcito SHALL take from the zip only `pet.json`, the spritesheet and an optional `animations.json` next to them. It SHALL NOT write outside the new assistant's folder, whatever the names in the zip, the id or `spritesheetPath` say. It SHALL limit the size of the zip, the number of entries, and the expanded size of each file, counted while it reads. A failed import SHALL leave nothing behind.

#### Scenario: Path that leaves the folder
- **WHEN** `spritesheetPath` is `..\..\evil.webp`
- **THEN** nothing is installed and the tab says that the path is not allowed

#### Scenario: Id that is a path
- **WHEN** the id is `..\..\evil`
- **THEN** it is installed in `<assistants folder>\evil`

#### Scenario: Other files in the zip
- **WHEN** the zip also has `setup.exe` and `personality.md`
- **THEN** they are not installed

#### Scenario: Small zip that expands to a huge file
- **WHEN** the spritesheet expands to more than the limit, whatever size the zip declares
- **THEN** Botcito stops reading at the limit, installs nothing and says that it is too big

#### Scenario: The disk fails halfway
- **WHEN** a file can't be written
- **THEN** the assistants in the folder are as they were before
