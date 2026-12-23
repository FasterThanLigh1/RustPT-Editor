# save-as Specification

## Purpose

Writes the edited report to a new file only after checking that the written file re-opens and differs from the original exactly where the user edited it, then tells the user what changed.

## Requirements

### Requirement: Save As with validation
Save As SHALL ask for a path. It SHALL write to a temporary file, re-open that file, and compare it with the original. It SHALL replace the target only if:
- the file re-opens;
- no record was added or removed;
- every record that changed place belongs to a section the session moved within its area;
- every changed record is one the session edited;
- every length-only change belongs to a record enclosing an edited one.

Otherwise it SHALL leave the target untouched, delete the temporary file and show the reason.

#### Scenario: Validated save
- **WHEN** the user moves a text object and saves as edited.rpt
- **THEN** edited.rpt exists, re-opens, and differs from the original only in that object's position record and the lengths of its enclosing records

#### Scenario: Validated save after a section move
- **WHEN** the user moves Details b above Details a and saves
- **THEN** the saved file re-opens and differs from the original only in the moved section's place, the section index records of that area, and the end sections of lines or boxes that pointed into the moved sections

#### Scenario: Validation fails
- **WHEN** the written file shows a change in a record the session did not edit
- **THEN** no file is written at the chosen path and the app names the unexpected change

#### Scenario: Save As without changes
- **WHEN** the user chooses Save As with no edits
- **THEN** the written file has the same records as the original

### Requirement: The open file is never the target
Save As SHALL refuse the path of the open file. Choosing another existing file SHALL replace it only after the save dialog's own confirmation.

#### Scenario: Same path refused
- **WHEN** the user picks the open file's own path in Save As
- **THEN** the app refuses and says to choose another name

### Requirement: Change summary
After a successful Save As, the app SHALL show a summary listing each changed object, formula or section, by report part, from the original value to the saved value:
- position and size in the ruler unit;
- a text run as old and new text;
- a formula as its old and new body;
- a section's height in the ruler unit;
- a section's place within its area, as its old and new label.

Changes undone before saving SHALL not be listed. The summary SHALL also say that the file was re-opened and checked. After saving, the app SHALL switch to the saved file and clear the history.

#### Scenario: Summary after two moves of one object
- **WHEN** the user moves Text1 twice and saves
- **THEN** the summary lists Text1 once, with its original and final position, and says the file was checked

#### Scenario: Summary after a section resize
- **WHEN** the user grows Page Footer b from 1.32 cm to 1.59 cm and saves
- **THEN** the summary lists Page Footer b with its height from 1.32 cm to 1.59 cm

### Requirement: Unsaved changes guard
With unsaved changes, opening another file, choosing a recent file or closing the window SHALL ask whether to discard the changes. Cancelling SHALL keep the document open with its history.

#### Scenario: Close with changes
- **WHEN** the user has moved an object and closes the window
- **THEN** the app asks before closing, and Cancel keeps the window open
