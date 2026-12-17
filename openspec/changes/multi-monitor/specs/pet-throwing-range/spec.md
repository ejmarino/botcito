# Spec Delta

## Purpose

Defines where a pet thrown with the slingshot can travel when the computer has one or more monitors, what it bounces off, and how it returns home.

## ADDED Requirements

### Requirement: Throwing range setting
Options SHALL have a throwing range setting with two choices, "All monitors" and "Stay on its monitor", with texts in every locale. The default SHALL be "All monitors". A settings file without the value SHALL load with the default and keep all its other settings. A change SHALL apply from the next throw.

#### Scenario: Old settings file
- **WHEN** Botcito starts with a `config.json` that has no throwing range
- **THEN** the range is "All monitors" and every other setting is kept

#### Scenario: One monitor
- **WHEN** the computer has one monitor
- **THEN** a throw behaves the same with both choices

### Requirement: Stay on its monitor
With "Stay on its monitor", a thrown pet SHALL stay inside the work area of the monitor that holds the centre of its body when the slingshot starts, and SHALL bounce off all four sides, including sides that touch another monitor.

#### Scenario: Throw towards the next monitor
- **WHEN** the range is "Stay on its monitor" and the pet is thrown at a side that touches another monitor
- **THEN** it bounces off that side

### Requirement: Cross where there is a monitor, bounce where there is not
With "All monitors", a thrown pet SHALL pass through every part of a monitor edge that touches another monitor and SHALL bounce off every part that does not. This SHALL hold for any layout: side by side with different heights, stacked, L-shaped, and monitors to the left of or above the primary (negative coordinates). Monitors that touch only at a corner, or that are separated by a gap, SHALL NOT be connected.

#### Scenario: Different heights
- **WHEN** a 1920 x 1080 monitor at (0, 0) touches a 1080 x 1920 monitor at (1920, -615), and the pet flies left from the second at a height above y = 0
- **THEN** it bounces off x = 1920, because the first monitor does not reach that height

#### Scenario: Open part of the same edge
- **WHEN** in that layout the pet flies left from the second monitor with its whole body between y = 0 and the first monitor's floor
- **THEN** it crosses to the first monitor without bouncing

#### Scenario: Falling off a higher floor
- **WHEN** the pet slides off the floor of one monitor onto a neighbour whose floor is lower
- **THEN** it falls to the neighbour's floor

#### Scenario: Monitor above with negative coordinates
- **WHEN** a monitor is directly above the primary and the pet is thrown up into the shared part of the edge
- **THEN** it crosses to the monitor above

#### Scenario: Gap or corner contact
- **WHEN** two monitors have a gap between them or touch only at a corner
- **THEN** the pet bounces and never crosses between them

### Requirement: The pet collides as a box
Collisions SHALL use the box around the pet's solid body. The pet SHALL cross an edge only where the whole side of the box fits the open part. If any part of that side meets a closed part, the pet SHALL bounce off it. A fast pet SHALL NOT skip over a closed part. During the whole flight the box SHALL stay inside the area where the pet may travel.

#### Scenario: Partly open edge
- **WHEN** the pet reaches an edge with the top half of its side in front of a monitor and the bottom half in front of no monitor
- **THEN** it bounces and stays fully visible on its side of the edge

#### Scenario: Landing on a step
- **WHEN** the pet comes down with only part of its feet over the higher floor
- **THEN** it rests on the higher floor, fully visible

#### Scenario: Opening smaller than the pet
- **WHEN** two monitors share an open part that is shorter than the side of the pet's box
- **THEN** the pet always bounces there

#### Scenario: Very fast throw
- **WHEN** one animation step would carry the pet past a narrow gap between monitors
- **THEN** it bounces at the gap

### Requirement: Taskbars are floors only at the outer border
The pet SHALL travel in the work areas, so a taskbar at an outer border SHALL act as a floor or wall. The part of a taskbar that lies between two touching monitors SHALL NOT block the pet.

#### Scenario: Taskbar between stacked monitors
- **WHEN** the upper monitor has a taskbar at its bottom edge and another monitor directly below, and the pet falls on it
- **THEN** the pet passes to the lower monitor

#### Scenario: Taskbar at the outer border
- **WHEN** the pet falls on a taskbar with no monitor below it
- **THEN** the pet lands on top of the taskbar

### Requirement: Scale changes in flight
When the centre of a flying pet's body enters a monitor with another scale, the pet SHALL take the size it has at rest on that monitor, SHALL keep its apparent speed, and SHALL stay inside the travel area. Gravity and launch strength SHALL look the same on every monitor.

#### Scenario: From 100% to 150%
- **WHEN** the pet flies from a 100% monitor to a 150% monitor
- **THEN** it becomes 1.5 times as large in pixels and moves 1.5 times as many pixels per second

### Requirement: Landing and walking home
When "After a launch" is "Walk back to launch point", the pet SHALL walk to its release point even from another monitor, through the openings between monitors, without leaving the visible area when such a route exists for its body. When it is "Stay where it lands", the landing place SHALL become the saved position. Catching the pet in flight SHALL work on every monitor it crosses.

#### Scenario: Home on the other monitor
- **WHEN** the pet lands on a neighbour whose floor is lower than its home monitor's floor, and must walk home
- **THEN** it goes through the open part of the shared edge and reaches the release point without being hidden on the way

#### Scenario: Caught on the second monitor
- **WHEN** the user presses on the pet while it flies over another monitor
- **THEN** the pet stops flying and follows the mouse

### Requirement: Aim preview follows the range
When the trajectory preview is on, it SHALL cross to other monitors in the cases where the pet would, and SHALL end where the pet would first hit something.

#### Scenario: Preview into the next monitor
- **WHEN** the range is "All monitors" and the aimed path goes through an open edge
- **THEN** the dots continue on the next monitor
