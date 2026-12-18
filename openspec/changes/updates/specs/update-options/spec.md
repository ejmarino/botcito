# Spec Delta

## Purpose

Defines the Updates section in Options, the tray entries for updates, their settings and their texts in English and Spanish.

## ADDED Requirements

### Requirement: Updates section
Options SHALL have an "Updates" ("Actualizaciones") section, last in the column, showing the running version and whether it is a main build or a release, the time and result of the last check, and a "Check now" button that is disabled while a check runs. When a newer version is offered, it SHALL show its version and date, a "View on GitHub" link built from the tag, "Download and update" and "Don't tell me about this version".

#### Scenario: Up to date
- **WHEN** the user opens the section after a check that found nothing newer
- **THEN** it shows the version, "You're up to date" and the time of the check

#### Scenario: Update found
- **WHEN** a check found 1.2.4
- **THEN** the section shows 1.2.4 with its date and the three actions

### Requirement: Settings for updates
The section SHALL let the user choose between "Released versions only" and "Also the main branch (testing)", and turn "Check at startup (and once a day)" on or off. They SHALL be saved in `config.json` under `updates`, and missing values SHALL take the defaults: follow by the running version, check on, nothing skipped. Changing what to follow SHALL start a new check.

#### Scenario: Turn off the check
- **WHEN** the user turns the startup check off and restarts Botcito
- **THEN** no request is made at startup or daily, and "Check now" still works

### Requirement: Say what leaves the computer
The section SHALL say that checking only asks GitHub (github.com/ejmarino/botcito) for a small file with the latest version, that nothing about the user or the computer is sent, and that GitHub sees the IP address as with any visit.

#### Scenario: Reading the note
- **WHEN** the user opens the section in Spanish
- **THEN** the note says it in Spanish, next to the startup check toggle

### Requirement: Tray entries
The tray menu SHALL start with a non-clickable item showing "Botcito <version>" and a "Check for updates" item that opens Options on the Updates section and starts a check. When a version is offered and not skipped, that item SHALL read "Update to <version>…" and open the same section.

#### Scenario: Found at startup
- **WHEN** the startup check finds 1.2.4
- **THEN** the tray menu shows "Update to 1.2.4…" and nothing else interrupts the user

### Requirement: English and Spanish
Every new text SHALL exist in `locales/en.json` and `locales/es.json`, and SHALL follow the language chosen in Options, including the tray items after a language change.

#### Scenario: Language change
- **WHEN** the user switches the language from English to Spanish
- **THEN** the tray shows "Buscar actualizaciones" and the section title is "Actualizaciones"
