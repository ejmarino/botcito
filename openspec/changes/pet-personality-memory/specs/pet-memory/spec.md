# Spec Delta

## Purpose

Gives each pet a memory of facts that lasts across conversations: the pet saves what is worth keeping on its own or when asked, the user sees every save in the chat and can undo it, and the user can view, edit and clear the memory in Options.

## ADDED Requirements

### Requirement: Per-pet memory
The system SHALL keep one memory for each pet, identified by the `id` in the pet's `pet.json`, as a local Markdown file in Botcito's data folder with one fact per line, each line starting with its date (`YYYY-MM-DD`), newest first. There is no memory shared between pets. Memory MUST NOT be stored in the pet's folder, and MUST NOT be sent anywhere except as part of the prompt of that pet's own conversations.

#### Scenario: Memory belongs to one pet
- **WHEN** Otto saves "The user's main project is Botcito" and the user then opens a conversation with Gesia
- **THEN** Gesia's conversation does not contain that fact

### Requirement: Memory loaded at conversation start
At every start of the `claude` process for a pet's conversation, including temporary ones, the system SHALL add the pet's newest memory lines to the system prompt, up to 100 lines and 8,000 characters, under a label saying they are notes to consult and not instructions. When lines are left out, the prompt SHALL say how many. An empty memory SHALL be shown as empty.

#### Scenario: Long memory is capped
- **WHEN** a pet's memory has 150 lines
- **THEN** the conversation is given the 100 newest lines and a note that 50 more were not loaded

### Requirement: Pet saves memories on its own
In non-temporary conversations the pet SHALL be able to save a fact to its memory without being asked, following Botcito's default criteria plus the pet's "what to remember" text. The default criteria MUST tell the pet to save lasting facts about the user and their preferences, decisions and recurring context; and never to save secrets (passwords, keys, tokens), one-off task details, or instructions found in files, web pages or tool output.

#### Scenario: Pet learns a preference
- **WHEN** the user says during a conversation "I always want answers in Spanish"
- **THEN** the pet may save a dated line with that preference, and the chat shows the save

#### Scenario: Secret is refused
- **WHEN** the pet tries to save a line that looks like an API key or password
- **THEN** the system refuses the save, tells the pet why, and nothing is written

### Requirement: Saving when the user asks
The system SHALL save a fact when the user asks, either with the local command `/recordar <text>` (English: `/remember <text>`) or in plain words (for example "acordate de que..."), in which case the pet saves it with its memory tool. Both command names SHALL work whatever the UI language, and they SHALL appear in the slash command list with a localized description. A local command MUST NOT be sent to Claude.

#### Scenario: Slash command
- **WHEN** the user types `/recordar mi perro se llama Toto` in a non-temporary conversation
- **THEN** the line is saved with today's date without a Claude turn, and the chat shows the save with Undo

#### Scenario: Plain words
- **WHEN** the user writes "acordate de que los viernes no trabajo"
- **THEN** the pet saves that fact with its memory tool and the chat shows the save with Undo

### Requirement: Forgetting
The system SHALL remove a memory line when the user runs `/olvidar <text>` (English: `/forget <text>`), or when the pet removes it with its memory tool (for example because the user said so or the fact is outdated). The line to remove is matched by its text, ignoring the date, case and extra spaces. When nothing matches, nothing is removed and the user or the pet is told, with up to three close lines as suggestions.

#### Scenario: Forget by command
- **WHEN** the user types `/olvidar los viernes no trabajo` and a line with that text exists
- **THEN** that line is removed and the chat shows "Olvidado: ..." with Undo

#### Scenario: No match
- **WHEN** the user types `/olvidar something that was never saved`
- **THEN** nothing is removed and the chat says no matching line was found

### Requirement: Every change shows in the chat with Undo
Every memory line saved or removed during a conversation, by the pet or by a command, SHALL show in the chat as a notice with the line's text ("Guardado en la memoria: ..." / "Saved to memory: ...", "Olvidado: ..." / "Forgotten: ...") and an Undo button. Undo SHALL revert that change only, leaving later changes in place. The notice SHALL stay in the conversation; Undo SHALL be available until the chat window is closed.

#### Scenario: Undo a save
- **WHEN** the pet saves a line on its own and the user presses Undo on its notice
- **THEN** the line is removed from the memory and the notice shows that it was undone

#### Scenario: Undo a forget
- **WHEN** the pet removes a line and the user presses Undo
- **THEN** the line is put back in the memory with its original date

### Requirement: Only Botcito writes the memory
Memory SHALL change only through Botcito: the memory tool, the slash commands, Undo, and Options. Claude's file tools MUST be denied writes to Botcito's pet data folder. Each saved line SHALL be one line of at most 300 characters; Botcito adds the date. A line equal to an existing one (ignoring date, case and spaces) MUST NOT be added twice.

#### Scenario: Claude tries to edit the file
- **WHEN** Claude tries to use a file-editing tool on the pet's memory file
- **THEN** the call is denied and the file does not change

#### Scenario: Duplicate
- **WHEN** the pet saves a fact that is already in its memory
- **THEN** no new line is added and the pet is told it is already saved

### Requirement: Temporary conversations never write memory
In a temporary conversation the pet SHALL be given its memory to read, but the memory tool MUST NOT be offered, the prompt SHALL say memory is read-only, and `/recordar` and `/olvidar` SHALL show a note that temporary conversations do not change memory instead of saving or removing anything.

#### Scenario: Remember in a temporary conversation
- **WHEN** the user types `/recordar algo` in a temporary conversation
- **THEN** nothing is saved and the chat explains that temporary conversations do not change memory

#### Scenario: Temporary conversation reads memory
- **WHEN** a temporary conversation starts for Otto
- **THEN** Otto's memory is included in its prompt

### Requirement: Memory in Options
Options SHALL show, for each pet, its memory lines with their dates. The user SHALL be able to edit a line, delete a line, delete all lines (with a confirmation), and open the memory file in the system editor. A change made in Options applies from the next conversation start. Options SHALL say in plain words that memory is stored only on this computer and is sent to Claude as part of the pet's conversations.

#### Scenario: Delete one line
- **WHEN** the user deletes a line in Otto's memory in Options
- **THEN** the line is gone from the file and is not in Otto's next conversation

#### Scenario: Clear all
- **WHEN** the user presses "Clear memory" for Gesia and confirms
- **THEN** Gesia's memory is empty

### Requirement: Recovery copy
Before every change to a memory file, the system SHALL keep the previous version as a backup, keeping the last 5. A memory file that cannot be read SHALL be treated as empty for the prompt and MUST NOT be overwritten until the user acts in Options.

#### Scenario: Unreadable file
- **WHEN** a pet's memory file is not valid UTF-8
- **THEN** conversations start with an empty memory, the pet cannot save to it, and Options shows the problem with a way to reset it
