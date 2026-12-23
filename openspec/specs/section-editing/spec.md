# section-editing Specification

## Purpose

Lets the user change a report's sections in the designer the way the Crystal Reports designer does: select a section, drag its bottom edge to change its height, drag it to a new place within its area, and move everything in it together.

## Requirements

### Requirement: Select a section
Clicking a section's label in the left gutter SHALL select that section and clear the object selection. The selected section's label SHALL be highlighted. The properties panel SHALL show the section's label, its name as stored in the report, and its height in the ruler unit. Selecting an object or pressing Esc SHALL clear the section selection.

#### Scenario: Click a gutter label
- **WHEN** the user clicks "Page Footer b" in the gutter
- **THEN** that label is highlighted, no object is selected, and the properties panel shows Page Footer b's height

### Requirement: Resize a section by dragging its bottom edge
Every section band SHALL have a resize zone along its bottom edge, spanning the gutter and the canvas, at least 5 pixels tall even when the section's height is 0. Pointing at it SHALL show a vertical-resize cursor. Dragging it SHALL change the section's height:
- the band and the sections below it follow the pointer while dragging;
- the new height is shown in the ruler unit during the drag;
- with snap on, the height lands on the grid;
- one drag is one change.

The height SHALL NOT go below the bottom edge of the lowest object in the section, including the end of a line or box that ends in it, or below 0. The page header and page footer together SHALL NOT be taller than the printable page height. A drag beyond a limit SHALL stop at the limit.

#### Scenario: Grow the page footer
- **WHEN** snap is on in centimetre mode and the user drags Page Footer b's bottom edge down by 0.25 cm
- **THEN** the section's height grows by one grid step and its objects keep their positions within it

#### Scenario: Shrink stops at the lowest object
- **WHEN** a section is 750 twips high, its lowest object ends at 720, and the user drags its bottom edge up by 200 twips
- **THEN** the height stops at 720

#### Scenario: Empty zero-height section
- **WHEN** a section has height 0 and no objects
- **THEN** its bottom-edge zone can still be grabbed and dragged down to give it a height

### Requirement: Type a section height
With a section selected, its height in the properties panel SHALL be editable. The same limits as dragging SHALL apply. A value outside them SHALL be refused with a message that names the limit, and the typed text SHALL stay in the field.

#### Scenario: Height below the lowest object
- **WHEN** the user types a height smaller than the bottom of the section's lowest object
- **THEN** the height does not change and the message gives the smallest allowed height

### Requirement: Reorder a section within its area
Dragging a section's gutter label up or down SHALL move the section to a new position among the sections of the same area. While dragging:
- a drop line SHALL show where the section will land;
- positions outside the section's own area SHALL show a not-allowed cursor and no drop line;
- releasing at such a position SHALL leave the section where it was.

With a section selected, Alt+↑ and Alt+↓ and the Format › Section › Move Up / Move Down menu items SHALL move it one place within its area. They SHALL be disabled when it is already first or last. The move SHALL keep the section's objects, height, name, format and conditional formulas. One move is one change. A move that would leave a line or box ending in a section above the one it starts in SHALL be refused with a message naming the object.

#### Scenario: Swap two group header sections
- **WHEN** the user drags the "Group Header #1b" label above "Group Header #1a"
- **THEN** the former #1b section is drawn first in that area with all its objects, and the labels read #1a, #1b in their new order

#### Scenario: Drop into another area refused
- **WHEN** the user drags a Details section's label into the page footer area
- **THEN** no drop line is shown, and on release the section stays where it was and nothing changes

#### Scenario: Keyboard move
- **WHEN** "Details b" is selected and the user presses Alt+↑
- **THEN** it becomes the first section of the Details area

### Requirement: Shift all objects in a section
Right-clicking a section's gutter label SHALL offer Select All in Section. It SHALL select every object in that section. When the selection is exactly all objects of one section, dragging it vertically or pressing ↑ or ↓ SHALL move every object in the section together, including lines, boxes, pictures and subreports, by the same vertical offset. One drag or key press is one change. The objects SHALL stay within the section: no object's top above 0, no object's bottom below the section's height. A line or box that ends in another section SHALL make the shift refused with a message naming it. A whole-section drag SHALL move vertically only. ← and → SHALL move only the objects that can be moved on their own, as today.

#### Scenario: Shift the page footer's content down
- **WHEN** the user grows Page Footer b, chooses Select All in Section, and presses ↓ once with snap on
- **THEN** Text32 and PageNofM1 both move down one grid step

#### Scenario: Shift includes a line
- **WHEN** a section holds a text object and a line that both lie inside it, and the user shifts the section's content up by 60 twips
- **THEN** both the text object and the line are 60 twips higher

#### Scenario: Locked object alone stays locked
- **WHEN** the user selects only a line and presses ↓
- **THEN** the line does not move

### Requirement: Section editing follows the document's edit rules
Section edits SHALL work in subreports exactly as in the main report when the subreport can be edited. They SHALL be unavailable in a read-only report or subreport. After a section edit, an open preview SHALL be rendered again.

#### Scenario: Read-only subreport
- **WHEN** the current subreport is shown read-only
- **THEN** its section edges cannot be dragged, its labels cannot be dragged, and the section menu items are disabled
