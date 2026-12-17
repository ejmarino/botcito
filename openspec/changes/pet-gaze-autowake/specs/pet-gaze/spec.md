# Spec Delta

## Purpose

Makes an awake pet with look poses turn to watch the mouse pointer while the user moves it, and stop when the mouse rests, without noticeable CPU cost and without getting in the way of other pet states.

## ADDED Requirements

### Requirement: Gaze starts after sustained movement
While the pet is awake, at rest and has look poses, the system SHALL start following the mouse pointer once the pointer has been moving continuously for more than 0.6 seconds, anywhere on any screen. Movement smaller than 3 physical pixels between samples SHALL be ignored. Pauses of up to 150 ms SHALL NOT break a continuous movement.

#### Scenario: Short flick does not trigger
- **WHEN** the user moves the mouse for 0.3 seconds and stops
- **THEN** the pet keeps its resting pose

#### Scenario: Sustained movement triggers
- **WHEN** the user moves the mouse for 0.7 seconds
- **THEN** the pet turns towards the pointer

### Requirement: Gaze stops after 2 seconds of stillness
While following, the system SHALL keep following the pointer until the pointer has not moved for 2 seconds. It SHALL then return the pet to its resting pose.

#### Scenario: Mouse rests
- **WHEN** the pet is following and the user leaves the mouse still for 2 seconds
- **THEN** the pet turns back to its resting pose and blinking resumes

#### Scenario: Brief stop keeps following
- **WHEN** the pet is following and the mouse stops for 1 second and then moves again
- **THEN** the pet keeps following without waiting for another 0.6 seconds

### Requirement: Pose points at the pointer
While following, the pet SHALL show the look pose whose direction is closest to the direction from the pet's head to the pointer. There are 16 directions, 22.5° apart, with 0° up and going clockwise. When the pointer is over the pet's window or close to it (the deadzone), the pet SHALL show its idle pose. A pointer resting near the boundary between two poses SHALL NOT make the pose flicker. The pet SHALL turn through the poses in between, the short way round, instead of jumping across.

#### Scenario: Pointer to the right
- **WHEN** the pet is following and the pointer is far to its right at head height
- **THEN** the pet shows the 90° pose

#### Scenario: Pointer over the pet
- **WHEN** the pet is following and the pointer moves onto the pet
- **THEN** the pet shows its idle pose, looking at the viewer

#### Scenario: Turning around
- **WHEN** the pet looks up and the pointer jumps below it
- **THEN** the pet passes through the poses in between before it looks down

### Requirement: Gaze yields to other states
Gaze SHALL NOT run while the pet is asleep or falling asleep, being dragged, in the slingshot or stalked modes, walking home, or playing a one-shot animation (wave, wake, stir). After sleep, a drag, the slingshot, stalked mode or walking home, following SHALL resume only after a new 0.6 seconds of movement. After a one-shot animation that interrupted an ongoing gaze, following SHALL resume directly if the mouse has not been still for 2 seconds. Blinking SHALL pause while the pet follows the mouse. Gaze SHALL NOT count as activity for falling asleep.

#### Scenario: Asleep ignores the mouse
- **WHEN** the pet is asleep and the user moves the mouse for 5 seconds
- **THEN** the pet keeps sleeping and does not turn

#### Scenario: After waking
- **WHEN** the pet wakes up while the user is moving the mouse
- **THEN** it starts following only after the mouse has kept moving for more than 0.6 seconds after the wake-up animation ended

#### Scenario: Click while following
- **WHEN** the pet is following and the user clicks it
- **THEN** it plays its usual click reaction, and then continues following if the mouse is still being moved

#### Scenario: Pet falls asleep while watching
- **WHEN** the user keeps moving the mouse away from the pet with no other activity until the "Fall asleep after" time passes
- **THEN** the pet stops following and falls asleep

### Requirement: No gaze while a chat window exists
Gaze SHALL run only when there is no chat window. While a chat window exists, whether open or minimized to the taskbar, the pet SHALL NOT follow the mouse, neither inside the chat nor in its own window. The pointer SHALL NOT be sampled for gaze during that time. When the chat window closes, following SHALL resume only after a new 0.6 seconds of movement.

#### Scenario: Chat open
- **WHEN** the chat window is open with the pet at rest and the user moves the mouse for 5 seconds
- **THEN** the pet in the chat does not turn

#### Scenario: Chat minimized
- **WHEN** the chat window is minimized, the pet is back on the desktop and the user moves the mouse for 5 seconds
- **THEN** the pet does not turn

#### Scenario: Chat closed
- **WHEN** the user closes the chat window and then moves the mouse for 0.7 seconds
- **THEN** the pet turns towards the pointer

### Requirement: Gaze option
Options SHALL have a "Follow the mouse with its eyes" setting, on by default, with its text in every locale. When it is off, the pet SHALL never follow the mouse and the pointer SHALL NOT be sampled for gaze.

#### Scenario: Turned off
- **WHEN** the user turns the option off and moves the mouse for 5 seconds
- **THEN** the awake pet does not turn

### Requirement: Cheap pointer tracking
The pointer position SHALL be read by polling at the pet's existing animation tick, at most about 30 times per second. It SHALL be read only while gaze can run: the pet is awake, it has look poses and the option is on. The system SHALL NOT install a global mouse hook.

#### Scenario: Sleeping pet does no tracking
- **WHEN** the pet is asleep
- **THEN** the pointer position is not read for gaze
