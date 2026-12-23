## ADDED Requirements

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
