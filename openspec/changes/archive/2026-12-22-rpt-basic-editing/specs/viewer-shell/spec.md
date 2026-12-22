## RENAMED Requirements

- FROM: `### Requirement: Viewing never modifies files`
- TO: `### Requirement: The open report is never modified`

## MODIFIED Requirements

### Requirement: The open report is never modified
The app SHALL NOT write to, rename, or lock against reading the opened .rpt file or any chosen XML file. It SHALL write only its own settings in the app data folder, PDF files at paths the user picks, and report files written by Save As to a path other than the open file.

#### Scenario: File unchanged after viewing
- **WHEN** the user opens a report, switches reports, previews with XML data, exports a PDF and closes the app
- **THEN** the .rpt file and the XML file have the same bytes and modification time as before

#### Scenario: File unchanged after editing
- **WHEN** the user opens a report, moves an object, edits a formula, saves to a new path with Save As and closes the app
- **THEN** the original .rpt file has the same bytes and modification time as before
