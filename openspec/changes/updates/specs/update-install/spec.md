# Spec Delta

## Purpose

Defines how Botcito downloads an update, checks it, asks before closing, runs the installer and starts again.

## ADDED Requirements

### Requirement: Download only on request
Botcito SHALL download an installer only when the user presses "Download and update" or "Install anyway", into `%LOCALAPPDATA%\botcito\updates`, showing the progress and allowing to cancel. Canceling SHALL delete the partial file. Partial files left from an earlier run SHALL be deleted at start.

#### Scenario: Progress and cancel
- **WHEN** the user starts a download and presses "Cancel" halfway
- **THEN** the download stops, the partial file is gone and the offer is shown again

### Requirement: Check the file before running it
The downloaded installer SHALL have exactly the size and SHA-256 of the details file, and SHALL NOT exceed 200 MB. Otherwise it SHALL be deleted, SHALL NOT be run, and the section SHALL say that the file does not match.

#### Scenario: Wrong hash
- **WHEN** the downloaded file's SHA-256 differs from the published one
- **THEN** the file is deleted, nothing is run, and the user can try again

#### Scenario: Longer than published
- **WHEN** the server sends more bytes than the published size
- **THEN** the download stops and fails the same way

### Requirement: Ask before closing a chat
Before running the installer, if a chat reply is being written or a question card is waiting, Botcito SHALL ask whether to update anyway or wait. If the chat is open and idle, it SHALL say that Botcito will close and the conversations are kept, and wait for the user to confirm. Choosing to wait SHALL keep the verified file and offer "Install" later.

#### Scenario: Reply being written
- **WHEN** the user presses "Download and update" while Claude is answering in the chat
- **THEN** after the download Botcito asks first, and choosing "Wait" leaves Botcito and the chat as they were

### Requirement: Update and start again
Botcito SHALL save its settings, record the pending version, start the installer in silent mode with the relaunch option and a log in `%LOCALAPPDATA%\botcito\updates\install.log`, and quit. The installer SHALL keep `%APPDATA%\botcito` and, when started with the relaunch option, SHALL start Botcito again when it ends, whether it succeeded or not. Started without that option it SHALL behave as before. If the installer can't be started, Botcito SHALL keep running and say so.

#### Scenario: Successful update
- **WHEN** the user updates from 1.2.3 to 1.2.4
- **THEN** Botcito closes, the installer's progress window appears without questions, Botcito 1.2.4 starts with the same settings and assistant, and the downloaded files are removed

#### Scenario: Failed install
- **WHEN** the installer fails or rolls back
- **THEN** the previous Botcito starts again and its Updates section says that the update to 1.2.4 did not finish, with a way to open the log and to try again

#### Scenario: Installer run by hand
- **WHEN** the user runs a downloaded installer by double-clicking it
- **THEN** it asks its usual questions and offers to start Botcito at the end, as today

### Requirement: No elevation
Updating SHALL NOT require administrator rights or show a UAC prompt for the per-user install.

#### Scenario: Standard user
- **WHEN** a user without admin rights updates
- **THEN** the update completes without a UAC prompt
