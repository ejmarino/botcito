# Spec Delta

## Purpose

Lets Botcito load codex-pet v2 packages, including their 16 look-direction poses, while every v1 package keeps loading and behaving as before.

## ADDED Requirements

### Requirement: v2 look poses are loaded from the image
The system SHALL load the 16 look poses of a pet when its spritesheet is a grid of 192 × 208 px cells with at least 11 rows and all 16 cells of rows 9 and 10 are non-empty. Row 9 columns 0-7 SHALL be the poses at 0°, 22.5°, ... 157.5°, and row 10 columns 0-7 the poses at 180°, ... 337.5°, measured clockwise with 0° pointing up. The `spriteVersionNumber` field of `pet.json` SHALL be accepted but SHALL NOT be required, and SHALL NOT stop a pet from loading.

#### Scenario: v2 package gets look poses
- **WHEN** the user loads a package whose `pet.json` has `"spriteVersionNumber": 2` and whose spritesheet is 1536 × 2288 with all look cells drawn
- **THEN** the pet loads with 16 look poses and can follow the mouse

#### Scenario: Version says 2 but the image is v1
- **WHEN** a package's `pet.json` says `"spriteVersionNumber": 2` but its spritesheet is 1536 × 1872
- **THEN** the pet loads as a v1 pet without look poses, and no error is shown

#### Scenario: Incomplete look rows
- **WHEN** a spritesheet has 11 rows but one of the 16 look cells is fully transparent
- **THEN** the pet loads without look poses and behaves as a v1 pet

### Requirement: v1 pets are unchanged
A pet without look poses SHALL load and animate as before this change: same rows, frames, hit area and behaviour, with only the guide timing fixes of "Guide frame timings" applied to all pets. Botcito SHALL NOT sample the global mouse position for gaze for it.

#### Scenario: Old package still works
- **WHEN** the user loads a v1 package (no `spriteVersionNumber`, 1536 × 1872)
- **THEN** it rests, blinks, waves, sleeps, is dragged and chats exactly as before, and never turns to look at the mouse

### Requirement: Extra idle frames are tolerated
The system SHALL accept an idle row with more frames than the guide's 6. The blink SHALL keep playing the first 6 idle frames with the guide's timings.

#### Scenario: Seven idle frames
- **WHEN** a pet's idle row has 7 non-empty cells
- **THEN** the pet loads and its blink plays columns 0-5 only

### Requirement: Guide frame timings
Every state that plays a guide row SHALL use that row's per-frame timings exactly as the codex-pet guide gives them:

- idle (the blink): 280, 110, 110, 140, 140, 320 ms;
- running-right and running-left (walking home): 120 ms per frame, 220 ms on the last;
- waving: 140 ms per frame, 280 ms on the last;
- jumping: 140 ms per frame, 280 ms on the last;
- failed (something went wrong in the chat): 140 ms per frame, 240 ms on the last;
- running (working): 120 ms per frame, 220 ms on the last;
- review (the user typing in the chat): 150 ms per frame, 280 ms on the last.

Botcito's own uses of part of a row, which the guide does not time, SHALL keep their slower timings and be documented: resting (idle frame 0 held), falling asleep, sleeping and waking on its own (stir), on part of the failed row for v1 pets and of the waiting row for v2 pets, and the look poses (held while following). Frames that are driven by drag distance or flight speed, rather than by time, are not covered by this requirement.

#### Scenario: Working loop
- **WHEN** the chat pet shows the working animation
- **THEN** columns 0-4 each show for 120 ms and column 5 for 220 ms

#### Scenario: Review loop
- **WHEN** the user types in the chat and the pet plays the review row
- **THEN** columns 0-4 each show for 150 ms and column 5 for 280 ms, looping

#### Scenario: Failed row
- **WHEN** something fails in the chat and the pet plays the failed row
- **THEN** columns 0-6 each show for 140 ms and column 7 for 240 ms, once

#### Scenario: v1 sleep is not sped up
- **WHEN** a v1 pet sleeps
- **THEN** it keeps the slow eyes-closed loop on the failed row instead of the failed row's 140 ms timing

### Requirement: v2 pets sleep on the waiting row
A pet with the v2 look poses SHALL fall asleep, sleep and wake on its own using its waiting row (row 6), with Botcito's own slow sleep timings instead of the guide's waiting timings: falling asleep plays columns 0, 1, 2 once at about 500 ms each; sleeping loops columns 3, 4, 5 as one slow breath of about 4 seconds (1200, 1200 and 1600 ms); waking on its own plays columns 2, 1, 0 at about 250 ms each and then rests. The chat's waiting state SHALL keep the guide's waiting timings. A pet without look poses SHALL keep sleeping on part of its failed row as before.

#### Scenario: Bundled pet falls asleep
- **WHEN** the bundled Otto has had no activity for the "Fall asleep after" time
- **THEN** it plays waiting columns 0-2 once, slowly enough to see each drowsy frame, and then loops columns 3-5 at about one breath every 4 seconds, with the floating "z"s

#### Scenario: v1 pet keeps its sleep
- **WHEN** a v1 pet falls asleep
- **THEN** it slumps on the failed row and sleeps looping failed columns 4-5, as before this change

### Requirement: Bundled pets are v2
The bundled Otto and Gesia SHALL ship as codex-pet v2 packages: `pet.json` declares `"spriteVersionNumber": 2`, the spritesheet has 11 rows with all 16 look poses, and each keeps its existing `personality.md`.

#### Scenario: Default pet can look around
- **WHEN** Botcito starts with the default bundled pet
- **THEN** the pet has 16 look poses, and its personality seed is the same as before the update
