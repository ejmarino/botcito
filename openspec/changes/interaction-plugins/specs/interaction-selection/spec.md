# Spec Delta

## Purpose

Defines the single way to start an interaction with the assistant, how the active one is chosen, and the Options tab for all of them.

## ADDED Requirements

### Requirement: One set of keys
There SHALL be one setting with the modifier keys for every interaction: any combination of Ctrl, Alt, Shift and Win, Ctrl by default. The keys SHALL match exactly, not more and not fewer. With no keys chosen, interactions SHALL be off.

#### Scenario: More keys than chosen
- **WHEN** the keys are Ctrl and the user presses the assistant with Ctrl and Shift held
- **THEN** it acts as a plain press

#### Scenario: Turned off
- **WHEN** no key is chosen
- **THEN** no press starts an interaction or opens the list, and the tab shows that interactions are off

### Requirement: Start the active interaction
With the keys held, pressing the left button on the assistant SHALL start the active interaction at the press, so that the interaction can use the drag. That press SHALL NOT open or close the chat, wave, or start a normal drag. If the active interaction can't be used, the press SHALL act as a plain one.

#### Scenario: Default settings
- **WHEN** the user holds Ctrl, presses the assistant and pulls
- **THEN** the slingshot appears and follows the mouse

#### Scenario: Active plugin missing
- **WHEN** the active interaction's plugin is no longer there
- **THEN** Ctrl + press is a plain press, the choice is kept, and the tab says that it is missing

### Requirement: Choose with the right button
With the keys held, pressing the right button on the assistant SHALL show a list of the usable interactions with the active one marked, and an entry that opens the Interactions tab. Choosing an interaction SHALL make it the active one and SHALL NOT start it. Without the keys, the right button SHALL do nothing, as before.

#### Scenario: Change the interaction
- **WHEN** the user presses Ctrl + right button and chooses "Agarrame si podés"
- **THEN** nothing starts, the next Ctrl + left press starts "Agarrame si podés", and Options shows it as active

#### Scenario: Closed without choosing
- **WHEN** the user clicks outside the list
- **THEN** it closes and the active interaction does not change

### Requirement: Interactions tab
Options SHALL have an "Interactions" tab ("Interacciones" in Spanish) with the active interaction, the keys, the range, and every detected plugin, bundled and external, with its name, author, version, origin, state and settings. The active interaction and the keys SHALL be the same settings that the right-button list uses. Changes SHALL apply from the next interaction. The slingshot and "Agarrame si podés" settings SHALL leave the General tab.

#### Scenario: Same setting in both places
- **WHEN** the tab is open and the user chooses another interaction with the right button
- **THEN** the tab shows the new one as active

### Requirement: When the assistant is busy
The keys with either button SHALL do nothing while the chat is open or the assistant is being dragged. A minimized chat SHALL NOT prevent interactions. While the assistant sleeps or walks home, the left button SHALL start the interaction, and the right button SHALL open the list without waking or stopping it. During an interaction, a press on the assistant SHALL grab it, with or without keys, and the list SHALL NOT open.

#### Scenario: Chat open
- **WHEN** the chat is open and the user presses the assistant in it with Ctrl held
- **THEN** nothing happens and the chat stays open

#### Scenario: Asleep
- **WHEN** the assistant sleeps and the user opens the list and closes it
- **THEN** the assistant is still asleep

#### Scenario: In the air
- **WHEN** the user presses the assistant during a flight
- **THEN** it follows the mouse as a normal drag

### Requirement: Range for every interaction
The setting that limits where the assistant can go, all monitors or only its own, SHALL apply to every interaction and SHALL keep the value the user had.

#### Scenario: One monitor
- **WHEN** the range is "Stay on its monitor" and any interaction runs
- **THEN** the assistant stays on that monitor

### Requirement: Old settings
A settings file from before this change SHALL be converted: the slingshot's keys SHALL become the keys, with the slingshot active. If the slingshot was off, the other mode's keys and that mode SHALL be used. If both were off, interactions SHALL be off. Every other setting of both modes SHALL be kept.

#### Scenario: Both modes with default keys
- **WHEN** Botcito loads a file with Ctrl for the slingshot, Alt for the other mode, escape speed 75 and bubbles
- **THEN** the keys are Ctrl, the slingshot is active, Alt + press is a plain press, and "Agarrame si podés" keeps 75% and bubbles

#### Scenario: Slingshot off
- **WHEN** the file has no keys for the slingshot and Alt for the other mode
- **THEN** the keys are Alt and "Agarrame si podés" is active

#### Scenario: Both off
- **WHEN** the file has no keys for either mode
- **THEN** interactions are off until the user chooses keys
