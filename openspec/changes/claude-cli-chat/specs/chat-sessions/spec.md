# Spec Delta

## Purpose

Lets the user keep, browse and resume past conversations with the pet, use throwaway temporary sessions, and move any session into Claude Code's own terminal UI.

## ADDED Requirements

### Requirement: Session history list
The system SHALL keep a list of the user's saved sessions. Each entry has a title (the first user message, shortened), the working folder, the last activity time and the Claude session id. The chat window SHALL show this list on request, newest first, and allow opening, renaming and removing entries. The list stores only this metadata; the conversation itself stays in Claude Code's own transcript.

#### Scenario: New saved session
- **WHEN** the user sends the first message in a normal session
- **THEN** the session appears at the top of the history list

#### Scenario: Remove from list
- **WHEN** the user removes a session from the list
- **THEN** it no longer appears in Botcito's list (Claude Code's own transcript is left untouched)

### Requirement: Resume a session
Opening a session from the list SHALL resume it in its working folder with Claude's memory of the conversation. Past messages SHALL be shown in the chat as far as Claude Code's transcript allows; when they cannot be loaded, the chat SHALL say so and still continue the conversation.

#### Scenario: Resume yesterday's session
- **WHEN** the user opens a session from yesterday and asks "where were we?"
- **THEN** Claude answers with knowledge of that conversation, in the same working folder

#### Scenario: Transcript missing
- **WHEN** Claude Code no longer has the transcript of a listed session
- **THEN** the chat shows that the session cannot be resumed and offers to start a new one in the same folder

### Requirement: Temporary session
The system SHALL offer a "temporary session" option when starting a session. A temporary session works like a normal one while the chat window is open, MUST NOT appear in the history list, and ends when the chat window closes. Claude Code SHALL be asked not to save it to disk, so it cannot be resumed later and "Continue in terminal" is not offered for it. The chat MUST show that the session is temporary.

#### Scenario: Temporary session ends
- **WHEN** the user closes the chat window during a temporary session
- **THEN** the session ends and never appears in the history list

#### Scenario: Minimize keeps it
- **WHEN** the user minimizes the chat window to the taskbar during a temporary session
- **THEN** the session continues and is still there when the window is restored

### Requirement: Default session on opening the chat
When the chat window opens, the system SHALL continue the most recent saved session if it was active within the last 8 hours. Otherwise it SHALL show a new, empty session. The user can always start a new session from the chat window.

#### Scenario: Reopen shortly after
- **WHEN** the user closes the chat and opens it again 10 minutes later
- **THEN** the previous saved session is shown and continues

### Requirement: Continue in terminal
The system SHALL offer a "Continue in terminal" action for any saved session that has a Claude session id. It SHALL open Windows Terminal (or a console window when Windows Terminal is missing) in the session's working folder, running `claude --resume <session id>`. Botcito SHALL stop its own `claude` process for that session first, so that two processes do not write the same session.

#### Scenario: Something the chat cannot show
- **WHEN** the user presses "Continue in terminal"
- **THEN** a terminal opens in the session's folder with Claude Code resuming that conversation, and the chat marks the session as continued in the terminal

#### Scenario: Back to the chat
- **WHEN** the user later sends a message in that session from the chat
- **THEN** the chat resumes the session, including what happened in the terminal

### Requirement: Localized text
All new user-facing text of the session list and actions SHALL exist in every locale file (English and Spanish).

#### Scenario: Spanish UI
- **WHEN** the UI language is Spanish
- **THEN** the session list, "temporary session" and "Continue in terminal" labels are in Spanish
