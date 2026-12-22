# design-view Specification

## Purpose

Shows the selected report's design the way the Crystal Reports designer does: sections, objects at their design positions, rulers, zoom, and an explorer of the report's fields and formulas.

## Requirements

### Requirement: Sections in design order
The design view SHALL show every section of the selected report from top to bottom in design order, each as a band with its design height and a label naming it as Crystal Reports does (for example "Report Header a", "Details"). Suppressed sections SHALL be shown, shaded, with their height.

#### Scenario: Section bands
- **WHEN** a report with a report header, page header, details, page footer and report footer is open
- **THEN** the design view shows five bands in that order, each with its label and its design height

#### Scenario: Suppressed section
- **WHEN** a section is suppressed in the report
- **THEN** its band is shaded but still shown at its design height

### Requirement: Objects at their design positions
Each object SHALL be drawn inside its section at its design position and size. Text objects SHALL show their text. Field objects SHALL show their field reference as Crystal Reports does (for example `{Orders.Amount}` or `{@Total}`). Boxes and lines SHALL be drawn with their line style. Text SHALL use the object's font face, size, weight and style.

#### Scenario: Object position
- **WHEN** an object's design bounds are left 1440, top 120, width 2880, height 240 twips
- **THEN** at 100% zoom it is drawn 1 inch from the section's left edge and 120 twips below its top, 2 inches wide and 240 twips high

#### Scenario: Field object label
- **WHEN** a field object shows the formula Total
- **THEN** it displays `{@Total}`

### Requirement: Unsupported objects as labelled locked boxes
Objects the viewer cannot draw (OLAP grids, maps, Flash objects, deferred and unknown objects) SHALL appear at their design position and size as boxes labelled with their kind and name, with a lock icon.

#### Scenario: Unknown object
- **WHEN** the report contains an object of unknown kind
- **THEN** the design view shows a box at its position, labelled with "Unknown" and its name, and a lock icon

### Requirement: Rulers
The design view SHALL show a horizontal ruler across the top and a vertical ruler for each section, in centimetres or inches as chosen by a unit toggle (centimetres by default, the choice remembered). Both SHALL follow the zoom and the scroll position.

#### Scenario: Unit toggle
- **WHEN** the user switches the unit to inches and restarts the app
- **THEN** the rulers are in inches

#### Scenario: Ruler follows zoom
- **WHEN** the user zooms to 200%
- **THEN** each ruler unit is drawn twice as long as at 100%

### Requirement: Zoom
The design view SHALL offer zoom from 25% to 400%, with buttons to zoom in and out, reset to 100%, and fit to the window width. Ctrl or Cmd with the mouse wheel SHALL also zoom.

#### Scenario: Zoom limits
- **WHEN** the zoom is 400% and the user zooms in
- **THEN** the zoom stays at 400%

### Requirement: Field explorer
The app SHALL list the selected report's database fields grouped by table, its formula fields, parameter fields, running total fields and groups. Selecting a formula SHALL show its full text and syntax (Crystal or Basic), read-only.

#### Scenario: View formula text
- **WHEN** the user selects the formula @Total in the explorer
- **THEN** the app shows its text and "Crystal syntax", and no way to edit it
