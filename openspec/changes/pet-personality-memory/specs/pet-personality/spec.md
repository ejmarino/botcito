# Spec Delta

## Purpose

Gives each pet its own personality and its own criteria for what is worth remembering, edited only by the user in Options and sent to Claude at the start of every pet conversation.

## ADDED Requirements

### Requirement: Per-pet personality text
The system SHALL keep one personality text for each pet, identified by the `id` in the pet's `pet.json`. Pets loaded from different folders with the same `id` SHALL share it. The text MUST be stored in Botcito's own data folder, never in the pet's folder and never in `pet.json`. The Spanish UI SHALL call it "Personalidad" (never "alma"); the English UI SHALL call it "Personality".

#### Scenario: Two pets keep different personalities
- **WHEN** the user writes one personality for Otto and another for Gesia, then switches between them
- **THEN** each pet's next conversation uses its own personality

#### Scenario: Pet folder is untouched
- **WHEN** the user edits the personality of a pet loaded from `~/.codex/pets/<id>`
- **THEN** no file in that folder changes, and the pet still loads in Codex as before

### Requirement: Personality seed
When a pet has no saved personality, the system SHALL use a seed text: the content of an optional `personality.md` file in the pet's package when present, otherwise a text built from the `description` in `pet.json`. The seed MUST NOT be saved until the user edits it. A pet package without `personality.md` MUST load exactly as before.

#### Scenario: Seed from description
- **WHEN** the user opens Options for a pet that has no saved personality and no `personality.md`
- **THEN** the personality field shows a text based on the pet's description

#### Scenario: Seed from package file
- **WHEN** a pet folder contains `personality.md` and the pet has no saved personality
- **THEN** that file's text is used as the personality

### Requirement: "What to remember" text per pet
The system SHALL keep, for each pet, an optional "what to remember" text (Spanish UI: "Qué recordar") that adds to Botcito's default memory criteria. It is stored and identified like the personality. When empty, only the default criteria apply.

#### Scenario: Extra criteria
- **WHEN** the user writes "Remember the names of my projects" in Gesia's "what to remember" field
- **THEN** Gesia's next conversation is given that text together with the default criteria

### Requirement: Edited only in Options
The personality and "what to remember" texts SHALL be editable only in Options, in a per-pet section that also offers "Restore default". The chat MUST NOT change them: no slash command writes them, the pet gets no tool that writes them, and Claude's file tools MUST be denied writes to Botcito's pet data folder. If the user asks the pet in chat to change its personality, the pet SHALL say that it is changed in Options.

#### Scenario: User asks in chat
- **WHEN** the user writes "from now on be more formal, change your personality"
- **THEN** the personality file does not change, and the pet tells the user to change it in Options

#### Scenario: Restore default
- **WHEN** the user presses "Restore default" for Otto's personality
- **THEN** Otto's saved personality is removed and the seed text is used again

### Requirement: Sent at every conversation start
At every start of the `claude` process for a pet's conversation (new, resumed or temporary), the system SHALL add to Claude's system prompt, after Claude Code's own prompt: the base pet text from the locale file, the pet's personality, a line stating the pet's current name, the default memory criteria, the pet's "what to remember" text, and the pet's memory. Changes made in Options SHALL apply from the next process start; a running conversation is not changed.

#### Scenario: Edit applies to the next conversation
- **WHEN** the user edits Otto's personality while an Otto conversation is open, then starts a new conversation
- **THEN** the open conversation keeps its old personality and the new one uses the edited text

#### Scenario: Resumed conversation gets the current text
- **WHEN** the user resumes an older Otto conversation from history after editing the personality
- **THEN** the resumed conversation uses the current personality

### Requirement: Size limits
The system SHALL limit the personality and the "what to remember" texts to 4,000 characters each. Options MUST show the remaining characters and refuse longer text.

#### Scenario: Too long
- **WHEN** the user pastes 5,000 characters into the personality field
- **THEN** Options shows that the text is too long and does not save it
