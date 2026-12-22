# viewer-shell Specification

## Purpose

The desktop app's frame: opening .rpt files, remembering recent ones, switching between the main report and its subreports, and guaranteeing that viewing never changes a file.

## Requirements

### Requirement: Open a report by dialog or drag and drop
The app SHALL open a .rpt file chosen in a native file dialog or dropped onto the window. When several files are dropped, the app SHALL open the first .rpt file and ignore the rest. Opening a new file SHALL replace the one currently shown.

#### Scenario: Open by dialog
- **WHEN** the user chooses Open and picks a valid .rpt file
- **THEN** the app shows that report's main report in the design view and the file name in the window title

#### Scenario: Open by drag and drop
- **WHEN** the user drops a valid .rpt file onto the window
- **THEN** the app opens it as if it had been chosen in the dialog

#### Scenario: Dropped file is not a report
- **WHEN** the user drops a file without a .rpt extension
- **THEN** the app keeps the current report open and says that only .rpt files can be opened

### Requirement: Damaged or unreadable files give a clear error
The app SHALL show a one-line error naming the file and the reason when a file cannot be read. It SHALL NOT crash, and it SHALL keep the previously open report, if any.

#### Scenario: Damaged file
- **WHEN** the user opens a truncated or corrupted .rpt file
- **THEN** the app shows an error such as "Cannot open d.rpt: not a Crystal Reports file" and stays usable

### Requirement: Recent files list
The app SHALL remember the last 10 files opened successfully, most recent first, across restarts. Opening a file already in the list SHALL move it to the top. Choosing an entry whose file no longer exists SHALL remove it from the list and show a message.

#### Scenario: Reopen from the list
- **WHEN** the user opens a.rpt, then b.rpt, restarts the app and opens the recent list
- **THEN** the list shows b.rpt above a.rpt, and choosing a.rpt opens it

#### Scenario: File removed from disk
- **WHEN** the user chooses a recent entry whose file has been deleted
- **THEN** the app removes that entry and says the file was not found

### Requirement: Report switcher
The app SHALL list the main report and each subreport by its name, in file order, and SHALL show the selected one in both the design view and the preview.

#### Scenario: Switch to a subreport
- **WHEN** a report with two subreports is open and the user selects the second subreport
- **THEN** the design view shows that subreport's sections and objects

#### Scenario: Report without subreports
- **WHEN** a report without subreports is open
- **THEN** the switcher shows only the main report

### Requirement: The open report is never modified
The app SHALL NOT write to, rename, or lock against reading the opened .rpt file or any chosen XML file. It SHALL write only its own settings in the app data folder, PDF files at paths the user picks, and report files written by Save As to a path other than the open file.

#### Scenario: File unchanged after viewing
- **WHEN** the user opens a report, switches reports, previews with XML data, exports a PDF and closes the app
- **THEN** the .rpt file and the XML file have the same bytes and modification time as before

#### Scenario: File unchanged after editing
- **WHEN** the user opens a report, moves an object, edits a formula, saves to a new path with Save As and closes the app
- **THEN** the original .rpt file has the same bytes and modification time as before

### Requirement: No network access
The app SHALL make no network requests and SHALL NOT load remote content.

#### Scenario: Offline use
- **WHEN** the machine has no network connection
- **THEN** every feature of the app works the same as when online
