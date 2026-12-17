# Spec Delta

## Purpose

Lets a sleeping pet wake up on its own from time to time and fall asleep again if nobody interacts with it, and defines what counts as activity for the fall-asleep timer.

## ADDED Requirements

### Requirement: Pet wakes up on its own
While the pet is asleep, the system SHALL wake it up by itself after the configured interval. The interval SHALL be randomized between 0.75 and 1.25 times the setting, counted from the moment the pet finished falling asleep. The wake-up SHALL use a calm "stir" animation, not the jump used when the pet is clicked. Any other wake-up SHALL cancel the pending one.

#### Scenario: Default interval
- **WHEN** the setting is 15 minutes and the pet has been asleep with no interaction
- **THEN** the pet stirs and wakes up at some moment between 11.25 and 18.75 minutes after it fell asleep

#### Scenario: Clicked before
- **WHEN** the user clicks the sleeping pet before the interval ends
- **THEN** the pet wakes with its usual jump, and the self wake-up does not happen later

### Requirement: Back to sleep without activity
After waking on its own, the pet SHALL be fully awake: it blinks and can follow the mouse. It SHALL fall asleep again after the normal "Fall asleep after" time if there is no activity.

#### Scenario: Nobody around
- **WHEN** the pet wakes on its own, "Fall asleep after" is 2 minutes and nothing happens
- **THEN** the pet falls asleep again 2 minutes after waking

### Requirement: Auto-wake setting
Options SHALL have a "Wake up on its own every" setting with the choices Off, 5, 10, 15, 20, 30, 45 and 60 minutes. The default SHALL be 15 minutes. Its text SHALL be in every locale. Off SHALL disable waking on its own. Settings files saved before this change SHALL load with the default.

#### Scenario: Off
- **WHEN** the setting is Off
- **THEN** the pet sleeps until the user clicks it or opens the chat

#### Scenario: Old settings file
- **WHEN** Botcito starts with a `config.json` that has no auto-wake value
- **THEN** waking on its own is on with 15 minutes

### Requirement: What counts as activity
The fall-asleep timer SHALL restart on any of these: a click or double-click on the pet, dragging it, the slingshot and stalked modes, walking back home, the chat window being open, and chat activity (sending a message, reply events, question cards), also while the chat is minimized. Mouse movement elsewhere on the screen SHALL NOT restart it, and neither SHALL the pet following the mouse.

#### Scenario: Busy conversation while minimized
- **WHEN** the chat is minimized and a reply keeps streaming for longer than the "Fall asleep after" time
- **THEN** the pet stays awake until the reply ends, and then the normal timer runs

#### Scenario: User works elsewhere
- **WHEN** the user keeps moving the mouse in other apps without touching the pet or the chat
- **THEN** the pet falls asleep after the "Fall asleep after" time
