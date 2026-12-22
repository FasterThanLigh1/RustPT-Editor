# font-check Specification

## Purpose

Tells the user which fonts a report needs that are not installed on this machine, so differences from Crystal Reports caused by font fallback are not mistaken for viewer bugs.

## Requirements

### Requirement: Name missing fonts
When a report is opened, the app SHALL check every font face used by the main report and its subreports against the installed font families, ignoring case. If any is missing, a warning bar SHALL name each missing font and list the report (main or subreport name) and objects that use it. If none is missing, no warning SHALL be shown.

#### Scenario: Missing font
- **WHEN** a report uses "Fake Font XYZ" in two objects and that font is not installed
- **THEN** the warning bar says "Fake Font XYZ" is not installed and lists the two objects

#### Scenario: All fonts installed
- **WHEN** every font the report uses is installed
- **THEN** no font warning is shown

#### Scenario: Case-insensitive match
- **WHEN** the report uses "arial" and "Arial" is installed
- **THEN** "arial" is not reported missing

### Requirement: Rendering continues with fallback fonts
A missing font SHALL NOT stop the design view, the preview or the PDF export. Text in a missing font SHALL be drawn with a fallback font.

#### Scenario: Preview with a missing font
- **WHEN** the user previews a report that uses a missing font
- **THEN** the preview renders and the font warning stays visible
