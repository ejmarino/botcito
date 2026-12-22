# Spec Delta

## Purpose

Defines what Botcito checks before it offers, downloads and runs an update, in which order, and what it does and tells the user when a check fails, so that only installers signed by the owner's keys are ever run.

## ADDED Requirements

### Requirement: Signature before anything else
For every details file it reads, Botcito SHALL also read `botcito-update.json.sig` from the same release, through the same rules for addresses and redirects, at most 4 KB. It SHALL verify the signature over the exact bytes received with its trusted keys before parsing them, and SHALL use only those verified bytes afterwards. A details file whose signature is missing, malformed, made by an unknown key or not valid SHALL be treated as not found for offering and installing, and reported as a signature problem.

#### Scenario: Valid signature
- **WHEN** the details file is signed by a trusted key
- **THEN** Botcito goes on to compare versions as before

#### Scenario: Changed details
- **WHEN** one byte of a signed details file is changed (for example, the SHA-256 of the installer)
- **THEN** nothing is offered, the Updates section says that the signature could not be verified, and the log names the release and the reason

#### Scenario: No signature file
- **WHEN** a release has `botcito-update.json` but no `botcito-update.json.sig` (as `v0.1.1`)
- **THEN** nothing from that release is offered and the section says that the published version is not signed

#### Scenario: Unknown key
- **WHEN** the signature is valid but made by a key that is not in the program
- **THEN** it is treated as not valid

### Requirement: Signed file must match what was asked
After the signature, Botcito SHALL check that the details file is for the place it was read from: from the main build, channel `main` and tag `alpha`; from the latest release, channel `release`, a tag other than `alpha` and a version without a pre-release part. A mismatch SHALL be treated as a signature problem.

#### Scenario: Main build served as a release
- **WHEN** the latest-release address returns a correctly signed details file of a main build
- **THEN** nothing is offered and the section says that the published version could not be verified

### Requirement: No downgrade or replay
A verified details file SHALL be offered only when its version is newer than the running one, as before. The only exception SHALL be the existing "Install <release> anyway" button, shown when a main build is newer than the latest release; that release SHALL pass the same signature and match checks, and it SHALL never be installed without the user pressing that button.

#### Scenario: Old signed release replayed
- **WHEN** Botcito 1.3.0 receives a correctly signed details file of 1.2.0 as the latest release
- **THEN** nothing is offered

#### Scenario: Install anyway needs a signature
- **WHEN** a main build follows releases and the latest release's signature is not valid
- **THEN** the "Install anyway" button is not shown and the section says that the published version could not be verified

### Requirement: Check the file before and right at running it
The downloaded installer SHALL match the size and SHA-256 of the verified details file. Right before starting it, Botcito SHALL compute its SHA-256 again from an open handle that keeps other programs from changing the file, and SHALL keep that handle until the installer process has started. A file that does not match SHALL be deleted and SHALL NOT be run. A downloaded file kept for later ("Wait") SHALL be run only against details verified in the same run of Botcito; details are never read back from disk.

#### Scenario: File replaced while waiting
- **WHEN** the user chose "Wait" and another program replaced the downloaded installer before "Install" was pressed
- **THEN** the new hash does not match, the file is deleted, nothing is run, and the section says that the file does not match

### Requirement: Failures run nothing and are explained
When any of these checks fails, Botcito SHALL run nothing, delete any downloaded file of that version, keep running, show a message in the Updates section in the chosen language (English or Spanish), and append the detail (address, key id, reason, expected and found values) with the time to `%LOCALAPPDATA%\botcito\updates\updates.log`, which SHALL be kept below 256 KB. There SHALL be no option to install a file that failed a check. A failure SHALL NOT show a dialog or a bubble outside the Updates section, and the tray SHALL NOT offer that version.

#### Scenario: Bad signature found at startup
- **WHEN** the startup check finds a details file with a bad signature
- **THEN** the tray does not change, the pet does nothing, and the Updates section shows the message and the time of the check

#### Scenario: Spanish
- **WHEN** the language is Spanish and the signature of the published version is not valid
- **THEN** the section says "No se pudo verificar la firma de la versión publicada. Botcito no la va a instalar."

### Requirement: Mixed results when following main
When following main, each place (main build and latest release) SHALL be verified on its own. A place that fails SHALL be reported and ignored, and the other SHALL still be offered if it is valid and newer.

#### Scenario: Unsigned latest release, signed main build
- **WHEN** Botcito follows main, the latest release is the unsigned `v0.1.1` and the main build is signed and newer
- **THEN** the main build is offered, and the section also says that the latest release is not signed
