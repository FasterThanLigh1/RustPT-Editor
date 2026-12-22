# rpt-read Specification

## Purpose

Open a Crystal Reports .rpt file and decode the main report and every subreport, so a person (or the write and scrub capabilities) can see the sections, objects, layout, fonts, text and formulas. Any input that is not a readable .rpt is rejected with a clear error.

## Requirements

### Requirement: Decode main report and every subreport
The system SHALL decode the root `Contents` stream and the `Contents` stream of every `Subdocument N` storage in a .rpt file. A subreport that fails to decode SHALL make the whole file fail with an error that names that subreport. Skipping it silently is not allowed.

#### Scenario: Report with subreports
- **WHEN** the user runs `rpt inspect report.rpt` on a file with a main report and two subreports
- **THEN** the output lists three reports: `main` first, then each subreport with its name and `Subdocument N` index

#### Scenario: Report without subreports
- **WHEN** the user runs `rpt inspect report.rpt` on a file with no `Subdocument` storages
- **THEN** the output lists only `main`, and the command exits with status 0

### Requirement: List structure, layout and fonts
For each report, `rpt inspect` SHALL list:
- every section, with its kind and height
- every object in each section, with its name, kind, left, top, width and height in twips
- the font of each object that has one: face, size and weight
- counts of text objects, text runs, formulas and cached images

#### Scenario: Object layout shown
- **WHEN** the user runs `rpt inspect report.rpt`
- **THEN** each object appears as a line with its section, name, kind, left, top, width, height and font

#### Scenario: Selectors match inspect output
- **WHEN** `inspect` prints a report name and an object name
- **THEN** those exact strings work as `--report` and `--object` in the edit commands

### Requirement: Text and formulas hidden by default
By default, `rpt inspect` SHALL NOT print the content of text runs or formula bodies. Text runs and formula bodies SHALL be printed only when `--show-text` is passed. Formula names and counts are always printed.

#### Scenario: Default output has no report text
- **WHEN** the user runs `rpt inspect report.rpt` without `--show-text`
- **THEN** the output has object names, counts and formula names, but no text-run content and no formula body

#### Scenario: Show text
- **WHEN** the user runs `rpt inspect report.rpt --show-text`
- **THEN** every text run is printed with its object name and run index, and every formula body is printed with its name
- **AND** Vietnamese characters appear correctly in UTF-8 output

### Requirement: Clear errors for bad input
When the input is damaged, truncated, empty, not a CFB file, or a CFB file without a `Contents` stream, the system SHALL exit with a non-zero status and a one-line error that names the file and the problem. The system SHALL NOT panic or print a stack trace for any input file.

#### Scenario: Non-.rpt file
- **WHEN** the user runs `rpt inspect notes.txt` on a plain text file
- **THEN** the command exits non-zero with an error saying the file is not a Crystal Reports file

#### Scenario: Truncated file
- **WHEN** the input is a valid .rpt cut short at any byte offset
- **THEN** the command exits non-zero with an error that names the file, and does not panic

#### Scenario: Corrupted stream
- **WHEN** bytes inside an encrypted `Contents` stream have been changed
- **THEN** the command exits non-zero with an error naming the stream (for example `Subdocument 2/Contents`), and does not panic

#### Scenario: Missing file
- **WHEN** the input path does not exist
- **THEN** the command exits non-zero with an error saying the file was not found
