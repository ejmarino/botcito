# Spec Delta

## Purpose

Defines what the pet shows while the chat window is open, so it reacts to the user typing, to Claude working and to failures, for every pet.

## ADDED Requirements

### Requirement: Idle while nothing happens
While the chat window is open and the user is not typing and Claude is not thinking or writing, the pet SHALL show idle with its normal blink. This SHALL include the time a question or permission card waits for the user's answer, and the moment a reply finishes.

#### Scenario: Card waiting for an answer
- **WHEN** Claude shows a permission card and the user does not type
- **THEN** the pet shows idle and blinks, and does not loop the waiting row

#### Scenario: Reply finished
- **WHEN** Claude finishes a reply
- **THEN** the pet goes back to idle

### Requirement: Review while the user types
While the user is typing in the chat input or in a card's text field, the pet SHALL loop the review row. When the user stops typing, the pet SHALL keep showing the review row for 3 seconds and then go back to the state it would otherwise show. Sending a message SHALL end the typing state at once. Typing SHALL take precedence over the running row.

#### Scenario: Typing a message
- **WHEN** the user types in the chat input
- **THEN** the pet loops the review row

#### Scenario: Pause while typing
- **WHEN** the user stops typing for 3 seconds without sending
- **THEN** the pet goes back to idle

#### Scenario: Answering a card
- **WHEN** a card is open and the user types feedback in its text field
- **THEN** the pet loops the review row, and goes back to idle 3 seconds after the last keystroke

### Requirement: Running while Claude works
While Claude is thinking or writing a reply and no card waits for an answer, the pet SHALL loop the running row (row 7), unless the user is typing.

#### Scenario: Message sent
- **WHEN** the user sends a message
- **THEN** the pet shows the running row at once, until the reply finishes, fails or a card opens

### Requirement: Failed when something goes wrong
When something fails in the chat, the pet SHALL play the whole failed row (row 5) once with the guide's timings and then go back to idle. This SHALL happen when a turn ends with an error, when the Claude Code process exits with an error or crashes, and when a setup card appears for a broken connection.

#### Scenario: Turn ends with an error
- **WHEN** Claude's turn ends with an error
- **THEN** the pet plays failed columns 0-7 once (140 ms each, 240 ms on the last) and then shows idle

#### Scenario: Setup problem
- **WHEN** the chat shows a setup card because Claude Code is missing or not signed in
- **THEN** the pet plays the failed row once and then shows idle
