# rpt-structure Specification

## Purpose

Creates and deletes objects and sections in a .rpt file from the command line, keeping names, counts and references consistent, so Crystal Reports still opens the file and shows exactly the change that was asked for.

## Requirements

### Requirement: Duplicate a text object
`rpt duplicate <in> <out> --report <part> --object <name> --left <twips> --top <twips> [--name <new>]` SHALL copy a text object that is not a field heading. The copy goes into the same section, at the given position, drawn above the section's other objects. It keeps the original's size, text and formatting. The command SHALL print the copy's name.

#### Scenario: Duplicate a plain text object
- **WHEN** the user runs `rpt duplicate in.rpt out.rpt --report main --object Text3 --left 1200 --top 360`
- **THEN** `rpt inspect out.rpt --show-text` lists Text3 unchanged and a new text object, named `Text<N>` with the lowest free N, in the same section at left 1200 and top 360, with Text3's size and text
- **AND** the section's object count is one higher

#### Scenario: Field heading refused
- **WHEN** the user duplicates a text object that is a field heading
- **THEN** the command exits non-zero, says that field headings cannot be duplicated, and writes no file

### Requirement: Add a text object
`rpt add-text <in> <out> --report <part> --section <section> --left --top --width --height --text <text> [--name <new>]` SHALL add a text object with one literal run holding the text. Its formatting SHALL be copied from the first text object in that part that is not a field heading and has exactly one paragraph with one literal run and no embedded fields. The text MAY contain any Unicode text, including Vietnamese. Line breaks and NUL characters SHALL be refused.

#### Scenario: Add Vietnamese text
- **WHEN** the user runs `rpt add-text in.rpt out.rpt --report main --section Section1 --left 0 --top 0 --width 2880 --height 240 --text "Tổng cộng"`
- **THEN** out.rpt lists a new text object in Section1 with that exact text, position and size, and the template object's font

#### Scenario: No template
- **WHEN** the part has no text object that qualifies as a template
- **THEN** the command exits non-zero, says why, and writes no file

### Requirement: Add a database field object
`rpt add-field <in> <out> --report <part> --section <section> --field <table.field> --left --top --width --height [--name <new>]` SHALL add a field object bound to a database field that already has a field definition in that part and is already referenced there (by a field object, a group or the like), so its table is known. Blob fields are not offered. Its formatting SHALL be copied from the first database field object in that part. Field definitions and the query session SHALL NOT change.

#### Scenario: Add a field the report already uses
- **WHEN** the user adds `product.sku` to the Details section of a report that already defines that field
- **THEN** out.rpt lists a new field object for `product.sku` at the given position and size, named `sku<N>` with the lowest free N
- **AND** the report's field definitions are unchanged

#### Scenario: Unknown field refused
- **WHEN** `--field` names a field the part has no definition for
- **THEN** the command exits non-zero, lists the fields that can be placed, and writes no file

### Requirement: Delete an object
`rpt delete <in> <out> --report <part> --object <name>` SHALL remove a text, field heading, field, line or box object, with all its formatting, and lower its section's object count by one. It SHALL refuse a field object that a field heading points to, a subreport object, and every other kind.

#### Scenario: Delete a text object
- **WHEN** the user deletes Text4
- **THEN** out.rpt no longer lists Text4, every other object is unchanged, and its section's object count is one lower

#### Scenario: Field with a heading refused
- **WHEN** the user deletes a field object that a field heading names
- **THEN** the command exits non-zero, names the heading, and writes no file

### Requirement: Add a section
`rpt add-section <in> <out> --report <part> --after <section> --height <twips> [--name <new>]` SHALL add an empty section to the area that holds `<section>`, directly after it. The new section copies its format flags from `<section>`. The area's section count SHALL be one higher. Every line or box whose end section comes at or after the new section's position SHALL still end in the same section as before.

#### Scenario: Add a section after Details
- **WHEN** the user adds a section after the Details section with height 300
- **THEN** out.rpt lists a new empty section named `Section<N>` directly after Details, in the same area, with height 300
- **AND** every object still sits in its original section, and every box still spans the same sections

### Requirement: Names stay unique
New object and section names SHALL be unique within their report part. A `--name` that is already used, or that is empty, SHALL be refused.

#### Scenario: Name in use
- **WHEN** `--name Text3` is given and Text3 exists
- **THEN** the command exits non-zero and writes no file

### Requirement: Placement within the section
A new or duplicated object SHALL lie within its section: left and top at least 0, right edge at most the page width, bottom edge at most the section height, and width and height at least 15 twips. A new section's height SHALL be at least 15 twips.

#### Scenario: Outside the section refused
- **WHEN** `--top` plus `--height` exceeds the section's height
- **THEN** the command exits non-zero, gives the section's size, and writes no file

### Requirement: Every output is checked before it is kept
Before writing, each command SHALL re-open its output and confirm all of the following:
- it decodes;
- only the parts it changed differ;
- every other stream is byte-identical;
- within the changed part, the records that were added or removed are exactly one object or section;
- the only other records with changed content are the counts and references the change requires.

Otherwise the command SHALL write nothing and report the unexpected difference. The input is never opened for writing, an existing output is refused without `--force`, and the input path is refused as an output.

#### Scenario: Verify after duplicate
- **WHEN** the user runs `rpt verify in.rpt out.rpt` after a duplicate
- **THEN** it lists one added run of records for the new object, a content change in the section's object count, and no removed records

#### Scenario: Unexpected difference
- **WHEN** the re-opened output shows a changed record that the operation does not account for
- **THEN** no output file exists and the command names the record

### Requirement: Resize a section
`rpt resize-section <in> <out> --report <part> --section <section> --height <twips>` SHALL set the height of one section. It SHALL refuse the following, and write no file:
- a height below the bottom edge of the section's lowest object, including the end of a line or box that ends in it;
- a negative height;
- a page header and page footer that together would be taller than the printable page height.

No object, other section or other record content SHALL change.

#### Scenario: Grow a page footer
- **WHEN** the user runs `rpt resize-section in.rpt out.rpt --report main --section PageFooterSection1 --height 900`
- **THEN** `rpt inspect out.rpt` lists PageFooterSection1 with height 900 and every object at its old position
- **AND** `rpt verify in.rpt out.rpt` lists one content change, in that section's record

#### Scenario: Shrink below an object refused
- **WHEN** the section's lowest object ends at 720 twips and `--height 600` is given
- **THEN** the command exits non-zero, gives 720 as the smallest allowed height, and writes no file

### Requirement: Move a section within its area
`rpt move-section <in> <out> --report <part> --section <section> (--before <section> | --after <section>)` SHALL move a section, with all its objects, format records and conditional formulas, to the given place among the sections of the same area.
- The target section SHALL be in the same area. Otherwise the command SHALL refuse, list the sections it can be placed next to, and write no file.
- Each section's index within its area SHALL be renumbered 0, 1, 2, … in the new order.
- Every line or box SHALL still end in the same named section as before.
- A move that would leave a line or box ending in a section above the one it starts in SHALL be refused, naming the object.
- The section and object counts SHALL NOT change.

#### Scenario: Swap two group header sections
- **WHEN** the user runs `rpt move-section in.rpt out.rpt --report main --section GroupHeaderSection5 --before GroupHeaderSection1`
- **THEN** `rpt inspect out.rpt` lists GroupHeaderSection5 before GroupHeaderSection1 in the group header area, each with the same objects, heights and format as before
- **AND** every line and box ends in the same named section as before

#### Scenario: Target in another area refused
- **WHEN** `--before` names a section in a different area
- **THEN** the command exits non-zero, lists the sections of the section's own area, and writes no file

### Requirement: Shift every object in a section
`rpt shift-section <in> <out> --report <part> --section <section> --dy <twips>` SHALL move every object in the section by `dy` twips vertically: text, field heading, field, line, box, picture, subreport and any other kind whose position the command can write. It SHALL refuse the following, and write no file:
- a section holding an object whose position the command cannot write, naming it;
- a line or box that starts in the section but ends in another one, naming it;
- a shift that would put any object above the section's top or below its bottom.

Only object positions, and the end positions of lines and boxes, SHALL change.

#### Scenario: Shift a section with a line
- **WHEN** a section holds Text1 at top 120 and Line1 from top 300 to bottom 300, and the user runs `rpt shift-section in.rpt out.rpt --report main --section Section1 --dy -60`
- **THEN** out.rpt lists Text1 at top 60 and Line1 at 240, with left positions and sizes unchanged

#### Scenario: Shift past the section bottom refused
- **WHEN** the lowest object ends 30 twips above the section's bottom and `--dy 60` is given
- **THEN** the command exits non-zero, gives the largest allowed shift, and writes no file

### Requirement: Section edits are checked before they are kept
Before writing, `resize-section`, `move-section` and `shift-section` SHALL re-open their output and confirm all of the following:
- it decodes;
- only the changed part differs, and every other stream is byte-identical;
- no record was added or removed;
- for `move-section`, the moved section's records are byte-identical to before except its index within the area;
- the only records with changed content are the ones the command edits: section heights and indexes, object positions, and line and box end positions and end sections;
- `rpt inspect` of the output shows exactly the requested change and nothing else.

Otherwise the command SHALL write nothing and name the unexpected difference. The input is never opened for writing, an existing output is refused without `--force`, and the input path is refused as an output.

#### Scenario: Verify after a move
- **WHEN** the user runs `rpt verify in.rpt out.rpt` after `move-section`
- **THEN** it reports the moved section's records as moved, plus content changes only in section index records and line or box end-section fields
