# report-preview Specification

## Purpose

Renders the selected report into pages using data from a local ADO.NET DataSet XML file and parameter values the user enters, and exports those pages to PDF.

## Requirements

### Requirement: Data from a local DataSet XML file
The preview SHALL take its rows from an ADO.NET DataSet XML file the user picks, with or without an inline schema. Each DataSet table SHALL feed the report table with the same name, and each column the field with the same name, ignoring case. Each value SHALL be converted to the type the report declares for that field. Subreports SHALL read their tables from the same file. The chosen file SHALL be remembered for the report's path.

#### Scenario: Rows appear in the details section
- **WHEN** the report's details section shows {Orders.Amount} and the XML has an Orders table with three rows
- **THEN** the preview shows three detail rows with those amounts, formatted as the report specifies

#### Scenario: Remembered XML file
- **WHEN** the user picked data.xml for a.rpt, closes the app and opens a.rpt again
- **THEN** the preview uses data.xml without asking

#### Scenario: Value of the wrong type
- **WHEN** a value in a number column cannot be read as a number
- **THEN** the preview is not shown and an error names the table, the row number and the column

#### Scenario: Missing table
- **WHEN** the report uses a table that the XML file does not contain
- **THEN** the preview renders with zero rows for that table and lists the missing table under "Rendering notes"

#### Scenario: No XML file chosen
- **WHEN** the user previews without choosing an XML file
- **THEN** the preview renders with zero rows

#### Scenario: Malformed XML
- **WHEN** the chosen file is not well-formed XML
- **THEN** the app shows an error with the line number and keeps the previous preview

### Requirement: Parameter prompt
Before rendering a report that has parameters, the app SHALL show a dialog listing each parameter by its prompt text, pre-filled with the last value used for this report's path, or else with the parameter's saved default. Values SHALL be checked against the parameter's type before rendering. Cancelling SHALL leave the preview unchanged.

#### Scenario: Remembered values
- **WHEN** the user previewed a.rpt with parameter FromDate = 2026-01-01 and previews a.rpt again
- **THEN** the dialog shows 2026-01-01 for FromDate

#### Scenario: Invalid value
- **WHEN** the user enters "abc" for a number parameter
- **THEN** the dialog marks that field as invalid and does not render

### Requirement: Page preview
The preview SHALL show the rendered pages at their page size, with the current page number and total pages, next and previous page controls, a go-to-page control, and zoom from 25% to 400%.

#### Scenario: Page navigation
- **WHEN** the preview has 5 pages and the user is on page 1 and chooses next page twice
- **THEN** page 3 of 5 is shown

### Requirement: Rendering notes
The preview SHALL list everything the renderer reports it could not reproduce, including unsupported objects and missing tables, each with the object or section it concerns.

#### Scenario: Unsupported object in the preview
- **WHEN** the report contains an OLAP grid
- **THEN** its space on the page is left empty and "Rendering notes" lists it by name

### Requirement: PDF export
The app SHALL export the current preview, with the same data and parameter values, to a PDF file at a path the user picks in a save dialog. Fonts that are installed SHALL be embedded. If the path exists, the save dialog SHALL ask for confirmation as the OS normally does.

#### Scenario: Export
- **WHEN** the user exports a 5-page preview to out.pdf
- **THEN** out.pdf is a valid PDF with 5 pages of the same size as the preview pages

#### Scenario: Export fails
- **WHEN** the chosen folder is not writable
- **THEN** the app shows an error naming the path and no partial file is left
