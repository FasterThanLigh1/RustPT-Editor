# text-formula-editing Specification

## Purpose

Lets the user change the literal text of text objects and the body of formulas, with a syntax check for formulas, using only the string edits that passed a save test in Crystal Reports.

## Requirements

### Requirement: Edit literal text runs
For a selected text object or field heading, the properties panel SHALL list its text runs in order. Literal runs SHALL be editable as single lines; embedded field references SHALL be shown read-only. Text SHALL be able to grow or shrink and use any Unicode text, including Vietnamese. A new line or a NUL character SHALL be refused with a message. A run whose stored text was not valid UTF-8 SHALL be read-only. Double-clicking a text object SHALL focus its first literal run in the panel.

#### Scenario: Grow a run with Vietnamese text
- **WHEN** the user changes a run from "Total" to "Tổng cộng"
- **THEN** the design view shows "Tổng cộng" and one undo step exists

#### Scenario: New line refused
- **WHEN** the user pastes text containing a line break into a run
- **THEN** the app refuses it and says that line breaks cannot be stored

#### Scenario: Embedded field is read-only
- **WHEN** a text object contains the run {Orders.Amount}
- **THEN** that run is shown but cannot be edited

### Requirement: Edit formulas
Selecting a formula in the field explorer SHALL open an editor with its text in its own syntax (Crystal or Basic). Apply SHALL replace the formula's body; the formula's name and syntax SHALL not change. Cancel SHALL discard the editor's changes.

#### Scenario: Change a formula
- **WHEN** the user changes @Total from `{Orders.Amount} * 2` to `{Orders.Amount} * 3` and chooses Apply
- **THEN** the formula's text is the new body and one undo step exists

### Requirement: Formula syntax check
The editor SHALL check the formula as the user types, using the formula's syntax and the report's known fields, formulas, parameters and running totals. It SHALL list each error and warning with its line and column. If any error is listed, Apply SHALL ask for a second confirmation ("Apply anyway") before applying.

#### Scenario: Error needs confirmation
- **WHEN** the formula text is `{Orders.Amount} *` and the user chooses Apply
- **THEN** the app lists the error with its position and applies only after the user chooses "Apply anyway"

#### Scenario: Unknown field
- **WHEN** the formula refers to {Orders.Amunt}, which the report does not have
- **THEN** the check lists an unknown-reference error for it
