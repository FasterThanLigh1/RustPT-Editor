# object-editing Specification

## Purpose

Lets the user select, move, resize, align and nudge report objects in the design view, and change their position and size in a properties panel, limited to the object kinds and edits that passed a save test in Crystal Reports.

## Requirements

### Requirement: Selection
Clicking an object SHALL select it and deselect the others. Shift-click (or Cmd-click on macOS, Ctrl-click on Windows) SHALL add or remove an object from the selection. Dragging on empty canvas SHALL select every object the rectangle touches. Esc or a click on empty canvas SHALL clear the selection. The most recently clicked object SHALL be the reference object, drawn with filled handles; the others SHALL get hollow handles.

#### Scenario: Multi-select
- **WHEN** the user clicks Text1, then Shift-clicks Field2
- **THEN** both are selected and Field2 is the reference object

#### Scenario: Rectangle selection
- **WHEN** the user drags a rectangle over empty canvas that touches three objects
- **THEN** those three objects are selected

### Requirement: Only proven object kinds can move or resize
Text objects, field headings and field objects SHALL be movable and resizable when their records were found in the file. Every other kind SHALL be locked: selecting it shows a lock icon, it never moves, and its position and size are read-only. The app SHALL refuse a move or resize of a locked object even if one is requested.

#### Scenario: Locked line
- **WHEN** the user selects a line and drags it
- **THEN** the line does not move and shows a lock icon

#### Scenario: Mixed selection
- **WHEN** a text object and a box are selected and the user drags them
- **THEN** only the text object moves

### Requirement: Drag and resize within the section
Dragging selected movable objects SHALL move them all by the same offset. Dragging one of the eight handles SHALL resize the object from that edge or corner. One drag SHALL be one change. Each object SHALL stay within its own section: left and top at least 0, right at most the page width, bottom at most the section height, and width and height at least 15 twips. Moving an object into another section is not supported.

#### Scenario: Drag
- **WHEN** snap is off, the zoom is 100% and the user drags a text object 40 pixels to the right
- **THEN** its left position increases by 600 twips and nothing else about it changes

#### Scenario: Clamp at section bottom
- **WHEN** the user drags a field object below the bottom of its section
- **THEN** it stops with its bottom edge on the section's bottom edge

#### Scenario: Resize from the top-left corner
- **WHEN** the user drags the top-left handle up and left by one grid step
- **THEN** the object's left and top decrease by one grid step and its width and height increase by one grid step

### Requirement: Snap to grid
With snap on, moved and resized edges SHALL land on the grid: 0.25 cm in centimetre mode and 1/8 in in inch mode, measured from the section's top-left corner. A toolbar toggle SHALL turn snap on or off. Snap SHALL be on by default and the setting SHALL be remembered.

#### Scenario: Snapped drag
- **WHEN** snap is on in inch mode and the user drops an object with its left edge at 1.30 in
- **THEN** its left edge is set to 1.25 in (1800 twips)

### Requirement: Align
With two or more objects selected, the app SHALL align the movable ones to the reference object by lefts, centres, rights, tops, middles or bottoms. One align SHALL be one change, and the result SHALL respect the section bounds.

#### Scenario: Align lefts
- **WHEN** three text objects are selected with the reference at left 1440 and the user chooses Align › Lefts
- **THEN** all three have left 1440

### Requirement: Keyboard nudge
Arrow keys SHALL move the selected movable objects by one grid step when snap is on, otherwise by 15 twips. Each key press SHALL be one change.

#### Scenario: Nudge right
- **WHEN** snap is off and the user presses Right twice
- **THEN** the selection moves 30 twips right and two undo steps exist

### Requirement: Position and size in the properties panel
For a single selected object, the properties panel SHALL show its name, kind, X, Y, width and height in the ruler unit, and its font, colour and border. X, Y, width and height SHALL be editable for movable objects. Name, kind, font, colour and border SHALL be read-only. A value outside the section bounds SHALL be refused with a message.

#### Scenario: Type a width
- **WHEN** a text object is selected and the user enters 3 cm as its width
- **THEN** its width becomes 1701 twips and the design view redraws it

#### Scenario: Font is read-only
- **WHEN** a text object is selected
- **THEN** its font face, size and style are shown with no control to change them

### Requirement: Same behaviour in subreports
Every editing feature SHALL work in subreports exactly as in the main report, when the file's subdocuments line up with its subreport list. Otherwise the subreport SHALL be shown read-only with a message saying it cannot be edited.

#### Scenario: Move in a subreport
- **WHEN** the user switches to a subreport and drags a text object
- **THEN** the object moves and only that subreport's records change when saved
