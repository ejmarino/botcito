# Spec Delta

## Purpose

Connects the pet's chat to the Claude Code CLI installed on the user's machine, in either Claude plan mode or API key mode, without Botcito ever handling Claude account credentials.

## ADDED Requirements

### Requirement: Use the user's installed, unmodified Claude Code
The system SHALL run only the `claude` program the user installed (found on `PATH`, or at a path the user sets in Options). It MUST NOT bundle, download, patch or wrap Claude Code. It MUST start it unmodified with its normal command-line flags.

#### Scenario: Claude Code is found on PATH
- **WHEN** the user opens the chat and `claude` is on `PATH`
- **THEN** the chat uses that program and shows no setup card

#### Scenario: A custom path is set
- **WHEN** the user has set a path to `claude.exe` in Options
- **THEN** the chat uses that path instead of `PATH`

### Requirement: Payment mode choice
The system SHALL offer two modes in Options: "Claude plan" and "API key". In Claude plan mode it MUST start `claude` without adding any credential. In API key mode it MUST pass the stored key only to the `claude` process it starts, as the `ANTHROPIC_API_KEY` environment variable. It MUST also make sure the CLI uses that key and not the user's plan sign-in.

#### Scenario: Claude plan mode
- **WHEN** the mode is "Claude plan" and the user sends a message
- **THEN** `claude` runs with the user's own sign-in, and Botcito adds no API key to its environment

#### Scenario: Claude plan mode with a stray API key in the environment
- **WHEN** the mode is "Claude plan" and the user's environment contains `ANTHROPIC_API_KEY`
- **THEN** Botcito removes that variable from the child process environment, so the user is not billed at API rates without choosing it

#### Scenario: API key mode
- **WHEN** the mode is "API key" and a key is stored
- **THEN** `claude` runs with that key in its environment and is billed to that key

#### Scenario: API key mode without a key
- **WHEN** the mode is "API key" and no key is stored
- **THEN** the chat shows a setup card that opens Options at the key field, and sends nothing

### Requirement: Secure API key storage
The system SHALL store the API key in Windows Credential Manager, never in `config.json`, logs or crash reports. Options MUST show the key masked and allow replacing or removing it.

#### Scenario: Saving a key
- **WHEN** the user pastes a key in Options and saves
- **THEN** the key is written to Windows Credential Manager, and `config.json` contains no key

#### Scenario: Removing a key
- **WHEN** the user removes the key in Options
- **THEN** the credential is deleted, and API key mode shows the setup card again

### Requirement: No handling of Claude account credentials
The system MUST NOT read, copy, store, send or forward Claude account tokens, OAuth credentials or Claude Code's credential files. It MUST NOT show its own Claude sign-in screen. It MAY learn whether the user is signed in only from the CLI's own commands and output.

#### Scenario: User is not signed in
- **WHEN** the mode is "Claude plan" and the CLI reports that the user is not signed in
- **THEN** the chat shows a setup card whose button opens a terminal running `claude`, where the user signs in through Claude Code's own screens; Botcito does not ask for any credential

### Requirement: Honest identification
The system SHALL identify itself to Claude Code by setting the `CLAUDE_CODE_ENTRYPOINT` environment variable to `botcito` in every `claude` process it starts.

#### Scenario: Process environment
- **WHEN** Botcito starts `claude` for a chat
- **THEN** the process environment has `CLAUDE_CODE_ENTRYPOINT=botcito`

### Requirement: Setup guidance
The system SHALL check, before the first message of a chat, that `claude` exists, that its version is at least the supported minimum, and that it is signed in (plan mode) or has a key (API key mode). When a check fails, the chat SHALL show a setup card that explains the problem, offers the next step and a "Check again" button, and always offers the other payment mode. Each setup card states one problem.

#### Scenario: Claude Code is not installed
- **WHEN** no `claude` program is found
- **THEN** the setup card explains what Claude Code is, links to the official install page, and offers "Check again"

#### Scenario: Claude Code is too old
- **WHEN** `claude --version` reports a version below the supported minimum
- **THEN** the setup card shows the installed and required versions and the `claude update` command

#### Scenario: Problem fixed
- **WHEN** the user fixes the problem and presses "Check again"
- **THEN** the setup card goes away and the composer is enabled

### Requirement: Plan mode terms notice
The system SHALL show a short notice next to the "Claude plan" option in Options. It MUST say that the mode uses the user's own Claude Code sign-in, that Anthropic's terms limit third-party use of plan logins, and link to Anthropic's terms. It MUST also say that the API key mode is the supported alternative.

#### Scenario: Choosing plan mode
- **WHEN** the user selects "Claude plan" in Options
- **THEN** the notice and the terms link are visible

### Requirement: Localized text
All new user-facing text SHALL exist in every locale file (English and Spanish).

#### Scenario: Spanish UI
- **WHEN** the UI language is Spanish
- **THEN** every setup card, notice and Options label of this capability is in Spanish
