# edit-history Specification

## Purpose

Keeps every edit as one command on an undo and redo stack held by the application core, so any sequence of edits can be stepped back and forward exactly.

## Requirements

### Requirement: Undo and redo
Every change (a drag, a resize, a nudge, an align, a property edit, a text edit, a formula edit, a section resize, a section move or a section content shift) SHALL be one command. Undo SHALL restore the report exactly as it was before the last command. Redo SHALL reapply it. A new command after an undo SHALL clear the redo steps. Cmd+Z / Ctrl+Z SHALL undo; Shift+Cmd+Z on macOS and Ctrl+Y on Windows SHALL redo. Toolbar buttons SHALL do the same and be disabled when there is nothing to undo or redo.

#### Scenario: Undo restores exactly
- **WHEN** the user moves an object, edits a formula, then undoes twice
- **THEN** the working report is byte-for-byte the same as the opened file

#### Scenario: Redo
- **WHEN** the user undoes a move and then redoes it
- **THEN** the object is back at its moved position

#### Scenario: New edit clears redo
- **WHEN** the user undoes a move and then nudges another object
- **THEN** redo is disabled

#### Scenario: Undo a section move
- **WHEN** the user drags Group Header #1b above #1a, resizes Page Footer b, then undoes twice
- **THEN** the working report is byte-for-byte the same as the opened file

### Requirement: History follows the document
The history SHALL belong to the open document. It SHALL keep at least the last 100 commands. Opening another file or a successful Save As SHALL clear it. The window title SHALL show a dot when there are unsaved changes.

#### Scenario: Unsaved marker
- **WHEN** the user moves an object
- **THEN** the window title shows a dot before the file name
