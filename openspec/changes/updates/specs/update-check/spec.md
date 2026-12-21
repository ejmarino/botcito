# Spec Delta

## Purpose

Defines how and when Botcito asks GitHub for a newer version, what it sends, how versions are compared and what is offered for each choice of builds to follow.

## ADDED Requirements

### Requirement: Only ejmarino/botcito over HTTPS
Botcito SHALL fetch update information only from `https://github.com/ejmarino/botcito/releases/latest/download/botcito-update.json` (releases) and `https://github.com/ejmarino/botcito/releases/download/alpha/botcito-update.json` (main), following at most 5 redirects and only to `https` on `github.com` or a host ending in `.githubusercontent.com`. It SHALL build every URL itself from that fixed prefix and the validated tag and file name; it SHALL NOT fetch or open a URL taken from a response or a file. Certificate errors SHALL be failures. Release builds SHALL ignore any setting or variable that changes the source.

#### Scenario: Redirect elsewhere
- **WHEN** a response redirects to `https://example.com/botcito-update.json` or to an `http` address
- **THEN** the check fails with an error and nothing is downloaded from there

#### Scenario: Name with a path
- **WHEN** a details file says the installer is `../evil.exe` or `https://x/y.exe`
- **THEN** the details file is not valid and nothing is offered

### Requirement: Only a request to GitHub leaves the computer
A check SHALL send only GET requests with a `User-Agent` of `Botcito/<version>`, and SHALL NOT send any identifier, setting, file or information about the user or the computer.

#### Scenario: What a check sends
- **WHEN** a check runs
- **THEN** its requests carry no query string, cookie or header besides the ones the HTTP stack needs and the `User-Agent`

### Requirement: Never in the way of starting
The startup check SHALL run in the background, 20 seconds after start, only when "check at startup" is on and the last check was more than an hour ago. Startup SHALL NOT wait for it, and a failure SHALL NOT show any dialog, bubble or notification. While Botcito runs, it SHALL check again every 24 hours with the same setting. Debug builds SHALL NOT check unless a test source is set.

#### Scenario: No connection at startup
- **WHEN** Botcito starts without network
- **THEN** it starts as fast as without this change, nothing is shown, and the Updates section says that it couldn't check, with the time

#### Scenario: Startup check off
- **WHEN** "check at startup" is off
- **THEN** Botcito makes no request until the user presses "Check now" or the tray entry

#### Scenario: Slow GitHub
- **WHEN** GitHub accepts the connection and then sends nothing
- **THEN** the check ends with an error after 15 seconds without data, and the pet and the windows keep working meanwhile

### Requirement: Nothing published is not an error
A 404 for the details file SHALL be reported as "nothing published" and not as an error.

#### Scenario: No releases yet
- **WHEN** the user follows releases and the repository has none
- **THEN** the section says that no versions have been published yet

### Requirement: Version order
Versions SHALL be ordered by semver precedence: major, minor and patch as numbers; a version with a pre-release part before the same one without it; pre-release parts one by one, numeric parts as numbers and below alphanumeric parts, alphanumeric parts in ASCII order, fewer parts first when the rest are equal; build metadata ignored.

#### Scenario: Main builds
- **WHEN** `1.2.4-alpha.0.9` and `1.2.4-alpha.0.10` are compared
- **THEN** `1.2.4-alpha.0.10` is newer

#### Scenario: Main build and its release
- **WHEN** `1.2.4-alpha.0.5` and `1.2.4` are compared
- **THEN** `1.2.4` is newer

#### Scenario: First tag after untagged builds
- **WHEN** `0.1.0-alpha.0.108` and `0.1.0` are compared
- **THEN** `0.1.0` is newer

### Requirement: What is offered
Following releases, Botcito SHALL offer the latest release if it is newer than the running version. Following main, it SHALL offer the newest of the main build and the latest release if it is newer than the running version. An equal or older version SHALL NOT be offered. A skipped version SHALL NOT change the tray, and a newer one SHALL be offered again. With no choice saved, Botcito SHALL follow main when the running version has a pre-release part and releases when it does not.

#### Scenario: Release user
- **WHEN** Botcito 1.2.3 follows releases and main has 1.2.4-alpha.0.5
- **THEN** nothing is offered

#### Scenario: Main user and a new release
- **WHEN** Botcito 1.2.4-alpha.0.5 follows main, the main build is 1.2.4-alpha.0.5 and the release 1.2.4 is published
- **THEN** 1.2.4 is offered

#### Scenario: Back from main to releases
- **WHEN** Botcito 1.2.4-alpha.0.5 switches to releases and the latest release is 1.2.3
- **THEN** nothing is offered, the section says the installed main build is newer than the latest release, and it shows a button to install 1.2.3 anyway

#### Scenario: Default for a release
- **WHEN** Botcito 1.2.3 runs for the first time with no choice saved
- **THEN** it follows releases
