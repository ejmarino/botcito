# Spec Delta

## Purpose

Defines "Catch me if you can", the mode in which the pet runs away from the mouse: how it starts, how it moves, where it can go and how it ends.

## ADDED Requirements

### Requirement: Start with keys and a press
The mode SHALL start when the user presses the pet with exactly the chosen modifier keys held, Alt by default. Options SHALL let the user choose any combination of Ctrl, Alt, Shift and Win, with the same control as the slingshot's keys, and choosing none SHALL turn the mode off. That press SHALL NOT open or close the chat, make the pet wave or start a drag. Repeated clicks SHALL NOT start the mode. The UI SHALL call it "Catch me if you can" in English and "Agarrame si podés" in Spanish.

#### Scenario: Alt and press
- **WHEN** the user holds Alt and presses the pet, with default settings
- **THEN** the mode starts, and neither the chat nor a wave follows

#### Scenario: Many clicks
- **WHEN** the user clicks the pet 15 times in a row without keys
- **THEN** the mode does not start

#### Scenario: Chat open
- **WHEN** the chat is open and the user presses the pet in it with the mode's keys held
- **THEN** nothing happens: the chat stays open

#### Scenario: Turned off
- **WHEN** no key is chosen for the mode
- **THEN** no press starts it

### Requirement: Never the same keys as the slingshot
The slingshot and this mode SHALL NOT share a key combination. Options SHALL NOT let the user choose a combination that the other one uses, and SHALL show why. If a settings file has the same combination for both, the slingshot SHALL keep it and this mode SHALL load turned off.

#### Scenario: Taken combination in Options
- **WHEN** the mode uses Alt, the slingshot uses Ctrl + Alt, and the user tries to remove Ctrl from the slingshot
- **THEN** the Ctrl button is dimmed and does nothing, and a line explains that the other one uses that combination

#### Scenario: Same keys in the file
- **WHEN** Botcito loads a `config.json` with Alt for both
- **THEN** Alt starts the slingshot and the mode is off

### Requirement: Old settings load
A settings file from before this change SHALL load with all its other settings kept. If repeated clicks were turned off, the mode SHALL load turned off. If the propulsion was Bubbles, it SHALL stay Bubbles. Otherwise the new defaults SHALL apply.

#### Scenario: File with the click setting
- **WHEN** Botcito loads a file with `stalked_clicks` 10 and `stalked_effect` "fire"
- **THEN** the mode starts with Alt, uses the gas jets, and every other setting is kept

### Requirement: Take-off upwards
When the mode starts, the pet SHALL leave upwards at once, with any propulsion, and then escape from the mouse. It SHALL NOT show an exclamation mark or wait first. If something solid is above, the usual collision rules SHALL apply with no special case. With the gas jets, the jet of the take-off SHALL come out downwards.

#### Scenario: Room above
- **WHEN** the mode starts with the pet on the floor
- **THEN** the pet jumps up clearly before it starts to dodge the mouse

#### Scenario: At the top edge
- **WHEN** the mode starts with the pet against a solid top edge
- **THEN** it bounces off the edge like a thrown pet and goes on escaping

### Requirement: Keep away from the mouse
The pet SHALL move away while the mouse is closer than its safe distance, faster the closer the mouse is, and solid edges SHALL push it along them. The safe distance SHALL be 20% of the width of the work area of the monitor the pet is on. "Escape speed" SHALL scale it with every propulsion. The pet SHALL NOT get stuck in a corner while the mouse is near.

#### Scenario: Mouse approaching
- **WHEN** the mouse comes within 384 px of the pet on a monitor 1920 px wide
- **THEN** the pet starts to move away

#### Scenario: Cornered
- **WHEN** the pet is in a corner and the mouse comes towards it and stops near
- **THEN** the pet gets out of the corner and reaches its safe distance

### Requirement: Escape across monitors
The escape SHALL use the same travel area, collision rules, scale changes and range setting as a throw. The range setting's text SHALL cover both. When the monitors change during the escape, the mode SHALL end as specified in `pet-placement`.

#### Scenario: Open edge
- **WHEN** the range is "All monitors" and the pet escapes towards an open part of an edge
- **THEN** it crosses to the next monitor

#### Scenario: One monitor only
- **WHEN** the range is "Stay on its monitor"
- **THEN** the pet escapes inside its monitor

### Requirement: Propulsion
Options SHALL offer "Gas jets", "Fire" and "Bubbles", with "Gas jets" as the default. With the gas jets, short separate jets SHALL push the pet, each coming out on the side opposite to the push, and between jets the pet SHALL drift with its speed. Once it is safe, small jets SHALL slow it down until it stops. Fire and Bubbles SHALL push continuously, as before this change.

#### Scenario: Escaping with jets
- **WHEN** the mouse chases the pet from the left with the gas jets on
- **THEN** jets come out on the pet's left side in bursts, and it drifts to the right between them

### Requirement: Frames with the gas jets
With the gas jets the pet SHALL play the recipe action `stalked_thrusters`, which a pet can override like any other. Without an override it SHALL use the airborne frames of the jumping row, in a slow loop.

#### Scenario: Pet without its own recipe
- **WHEN** a pet with no `animations.json` escapes with the gas jets
- **THEN** it floats with the jumping row's airborne frames, and no warning is shown

### Requirement: End of the mode
The mode SHALL end when the pet has stopped beyond its safe distance, and the pet SHALL stay there, or when the user presses on it, which turns into a normal drag. Presses in the first second SHALL NOT grab it.

#### Scenario: Left alone
- **WHEN** the mouse stays still beyond the safe distance
- **THEN** the pet stops within a few seconds and rests where it is

#### Scenario: Caught
- **WHEN** the user presses on the escaping pet after the first second
- **THEN** the pet stops escaping and follows the mouse
