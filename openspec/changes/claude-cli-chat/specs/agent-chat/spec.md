# Spec Delta

## Purpose

Lets the user work with the pet as an agent through Claude Code: replies stream in the chat, and every tool use, permission request, question and plan is shown and answered with graphical cards.

## ADDED Requirements

### Requirement: Working folder
The system SHALL run each session in a working folder that the user chooses with a folder picker. The folder MUST be visible in the chat window, and changing it MUST start a new session. Before the user chooses one, the default is the user's home folder.

#### Scenario: Choosing a folder
- **WHEN** the user picks a folder from the chat's folder control
- **THEN** a new session starts in that folder, and the folder name shows in the chat

#### Scenario: Folder no longer exists
- **WHEN** a session's folder has been deleted
- **THEN** the chat shows an error and asks the user to choose another folder, instead of starting `claude`

### Requirement: Streaming replies
The system SHALL show the pet's reply as it is produced, rendered as Markdown, and mark the end of the turn when Claude reports the result. Claude's thinking MUST NOT be shown as reply text. While Claude thinks, the chat SHALL show a "thinking" indicator.

#### Scenario: Reply streams
- **WHEN** the user sends a message
- **THEN** text appears in the pet's reply piece by piece, and the turn ends when Claude reports its result

#### Scenario: Claude reports an error
- **WHEN** a turn ends with an error (for example, a usage limit or a network error)
- **THEN** the reply is marked failed with Claude's message, and "Retry" is offered

### Requirement: Tool cards
The system SHALL show each tool use as a compact card with the tool name, a one-line summary of its input (for example the file path or the command), and its status (running, done, failed). The tool's output MUST be collapsed by default and expandable.

#### Scenario: Pet reads a file
- **WHEN** Claude uses the Read tool on `src/main.rs`
- **THEN** a card "Read src/main.rs" appears as running, then shows done when the result arrives

### Requirement: Permission cards
When Claude asks for permission to use a tool, the system SHALL show a permission card with the tool, what it will do, and Claude's reason if given. The card SHALL offer "Allow once", "Allow for this session" and "Deny"; "Deny" SHALL accept optional feedback text that is sent to Claude. The turn waits until the user answers. A request that Claude withdraws MUST disappear without an answer.

#### Scenario: Allow once
- **WHEN** the user presses "Allow once" on a request to run a command
- **THEN** the command runs, and the next similar request asks again

#### Scenario: Allow for this session
- **WHEN** the user presses "Allow for this session"
- **THEN** the tool runs, and Claude does not ask again for the same rule during this session

#### Scenario: Deny with feedback
- **WHEN** the user presses "Deny" and types "use the test folder instead"
- **THEN** the tool does not run, and Claude receives the denial together with that text

#### Scenario: Request withdrawn
- **WHEN** Claude cancels a pending permission request
- **THEN** its card is removed and no answer is sent

### Requirement: Question cards
When Claude asks the user questions (Claude Code's `AskUserQuestion` tool), the system SHALL show a question card for each question. Single-choice questions show their options as a choice of one; multiple-choice questions allow several; every question also offers a free-text "Other" answer. A "Submit" button SHALL send all the answers to Claude together. Question cards MUST NOT be answered automatically in any permission mode.

#### Scenario: Single choice
- **WHEN** Claude asks one question with options A, B and C, and the user picks B and submits
- **THEN** Claude receives B as the answer to that question

#### Scenario: Multiple choice with Other
- **WHEN** a multiple-choice question is shown, and the user ticks A, types "something else" in Other, and submits
- **THEN** Claude receives A and "something else" as the answers

### Requirement: Plan approval
When Claude presents a plan for approval (Claude Code's `ExitPlanMode` tool), the system SHALL show the plan as Markdown in a plan card with "Approve" and "Keep planning". "Keep planning" SHALL accept optional feedback. Plan approval MUST NOT be granted automatically in any permission mode.

#### Scenario: Approve
- **WHEN** the user approves the plan
- **THEN** Claude leaves plan mode and starts working in the permission mode that was chosen before planning

#### Scenario: Keep planning with feedback
- **WHEN** the user presses "Keep planning" and writes "split step 2"
- **THEN** Claude stays in plan mode and receives the feedback

### Requirement: Stop
While a turn is running, the system SHALL show a stop button in place of send. Pressing it SHALL interrupt Claude's current turn, cancel open cards of that turn, and keep the session usable for the next message.

#### Scenario: Stop a long task
- **WHEN** the user presses stop while Claude is running a command
- **THEN** the turn ends as stopped, open cards close, and the user can send a new message in the same session

### Requirement: Escape interrupts, never closes
While a turn is running, pressing Esc in the chat window SHALL do the same as the stop button. When no turn is running, Esc SHALL do nothing; in particular it MUST NOT close the chat window. Closing stays on the close button (and the taskbar's Close).

#### Scenario: Esc during a reply
- **WHEN** Claude is replying and the user presses Esc
- **THEN** the turn ends as stopped, exactly as with the stop button, and the chat stays open

#### Scenario: Esc when idle
- **WHEN** no reply is running and the user presses Esc
- **THEN** nothing happens and the chat window stays open

### Requirement: Selectable and copyable text
The text of every message (user and pet) SHALL be selectable with the mouse, and Ctrl+C SHALL copy the selection. Every finished message SHALL have a copy button that copies its whole text, and every code block SHALL have its own copy button that copies the code only.

#### Scenario: Copy part of a reply
- **WHEN** the user drags over part of a reply and presses Ctrl+C
- **THEN** exactly the selected text is on the clipboard

#### Scenario: Copy a code block
- **WHEN** the user presses the copy button of a code block
- **THEN** the clipboard holds the code without the fences or the language name

### Requirement: Slash commands
Messages that start with "/" SHALL be sent to Claude Code as commands. When a command prints output (for example `/context`, `/cost`, `/model`, `/compact`), the chat SHALL show that output as the reply, rendered as Markdown. When Claude Code reports that a command is not available outside its terminal UI, the chat SHALL show Claude's message plus a localized note that the command only works in Claude Code's terminal.

#### Scenario: Command with output
- **WHEN** the user sends `/context`
- **THEN** the reply shows Claude Code's context usage table

#### Scenario: Interactive-only command
- **WHEN** the user sends `/help` and Claude Code answers that it is not available in this environment
- **THEN** the reply shows that answer and a note that the command only works in Claude Code's terminal

### Requirement: Slash command suggestions
When the message being typed starts with "/" and has no space yet, the chat SHALL show a list of the commands Claude Code reports for the session (built-in commands, the user's and the project's custom commands, and skills), filtered by the typed text, each with its description when available. The list SHALL be navigable with the arrow keys; Enter or Tab or a click SHALL put the chosen command in the input; Esc SHALL close the list without interrupting anything.

#### Scenario: Filter commands
- **WHEN** the user types `/con`
- **THEN** the list shows the commands whose names contain "con" (such as `context` and `config`, but not `compact`), each with its description

#### Scenario: Pick a command
- **WHEN** the list is open and the user presses Enter on `context`
- **THEN** the input becomes `/context ` and the list closes, and nothing is sent yet

### Requirement: Model and permission mode pickers
The system SHALL offer a model picker and a permission mode picker in the chat window. The permission modes are: ask before edits (default), accept edits automatically, plan first, and allow everything. The pickers apply to the next turn and are remembered as defaults for new sessions. Choosing "allow everything" MUST require a confirmation that explains the risk.

#### Scenario: Change model
- **WHEN** the user picks another model between turns
- **THEN** the next turn uses that model

#### Scenario: Allow everything
- **WHEN** the user picks "allow everything"
- **THEN** a confirmation explains that the pet will edit files and run commands without asking, and the mode applies only after the user confirms

### Requirement: Safe first-run tools
A new session SHALL start in the "ask before edits" permission mode unless the user has chosen another default, so that no file edit or command runs without a card.

#### Scenario: First message in a new install
- **WHEN** a new user's first request makes Claude want to edit a file
- **THEN** a permission card appears before the edit happens

### Requirement: Pet reacts to chat state
The pet in the chat window SHALL play the "running" animation while Claude is thinking or using tools, and the "waiting" animation while a permission, question or plan card is waiting for the user. When a turn finishes it SHALL play "review" once, and on errors it SHALL play "failed". When idle, the pet SHALL return to its normal behavior.

#### Scenario: Waiting for permission
- **WHEN** a permission card is open
- **THEN** the pet plays its waiting animation until the user answers

### Requirement: Process lifetime
The system SHALL end any `claude` process it started when its chat session ends, when the chat window closes, and when Botcito quits. It MUST NOT leave orphan processes. If the process exits unexpectedly, the current turn SHALL be marked failed with a clear message, and the next message SHALL start a new process that resumes the same session (for a temporary session, which is not saved to disk, the chat SHALL say the conversation was lost and start a new temporary session).

#### Scenario: Botcito quits during a turn
- **WHEN** the user quits Botcito from the tray while Claude is working
- **THEN** the `claude` process and its child processes end

#### Scenario: Process crashes
- **WHEN** the `claude` process exits during a turn
- **THEN** the reply shows as failed, and sending again resumes the same conversation

### Requirement: Localized text
All new user-facing text of the chat (cards, buttons, pickers, indicators) SHALL exist in every locale file (English and Spanish). Text that comes from Claude is shown as Claude sends it.

#### Scenario: Spanish UI
- **WHEN** the UI language is Spanish
- **THEN** the card buttons read in Spanish (for example "Permitir una vez", "Denegar")
