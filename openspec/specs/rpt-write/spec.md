# rpt-write Specification

## Purpose

Save an edited copy of a .rpt file that Crystal Reports still accepts. Each edit changes only what was asked for. `verify` and `batch` let a person check that claim on any set of reports and record the results.

## Requirements

### Requirement: Roundtrip without changes
`rpt roundtrip <in> <out>` SHALL decode and re-encode every `Contents` stream: the root one and every subreport's. This puts the full save path through Crystal Reports at the final gate. The output SHALL decode to exactly the same records as the input in every report and subreport. Every non-`Contents` stream SHALL be byte-identical to the input.

#### Scenario: Roundtrip preserves every record
- **WHEN** the user runs `rpt roundtrip in.rpt out.rpt` and then `rpt verify in.rpt out.rpt`
- **THEN** verify reports zero changed records, and lists each `Contents` stream as "re-encoded, records identical"
- **AND** no other stream is listed as changed

### Requirement: Untouched streams stay byte-identical
For every edit command, every CFB stream other than the one `Contents` stream that holds the edited record SHALL be byte-identical to the input. The output SHALL have the same set of stream paths as the input.

#### Scenario: Edit in a subreport
- **WHEN** the user edits an object in `Subdocument 1/Contents`
- **THEN** the root `Contents`, every other `Subdocument N/Contents` and all non-`Contents` streams are byte-identical to the input

### Requirement: Edits change only the intended record
After `move`, `resize`, `set-text` or `set-formula`, decoding the output SHALL show:
- exactly one record whose content changed: the targeted record
- that the only other changed records are the targeted record's enclosing records, and the only change in each is its length field
- that no record was added, removed or reordered

#### Scenario: Move changes one position record
- **WHEN** the user runs `rpt move in.rpt out.rpt --report main --object Text1 --left 1440 --top 720`
- **THEN** `rpt verify in.rpt out.rpt` reports one content change, in Text1's position record, with left=1440 and top=720
- **AND** it reports no other content changes

#### Scenario: Resize changes one size record
- **WHEN** the user runs `rpt resize in.rpt out.rpt --report main --object Field2 --width 2880 --height 300`
- **THEN** verify reports one content change, in Field2's size record, with the new width and height

#### Scenario: Move or resize in a subreport
- **WHEN** the user runs `move` or `resize` with `--report` naming a subreport
- **THEN** the change lands in that subreport's `Subdocument N/Contents`, and the main report decodes unchanged

### Requirement: Text and formulas can grow or shrink
`set-text` SHALL replace one run of a text object. `set-formula` SHALL replace one formula body. The new value MAY be longer or shorter than the old one, and MAY contain Vietnamese characters. If the record format cannot represent a character in the new value, the command SHALL refuse with an error naming the character, and SHALL NOT write a substitute character.

#### Scenario: Longer Vietnamese text
- **WHEN** the user runs `rpt set-text in.rpt out.rpt --report main --object Text1 --run 0 --text "Phiếu xét nghiệm – Bệnh viện Đa khoa"` and the new text is longer than the old run
- **THEN** `rpt inspect out.rpt --show-text` shows that exact text for Text1 run 0
- **AND** verify shows one content change, plus length-only changes in that record's enclosing records

#### Scenario: Shorter text
- **WHEN** set-text replaces a run with a shorter string
- **THEN** the output decodes with the shorter text, and verify shows the same pattern of changes

#### Scenario: Formula grows then shrinks back
- **WHEN** set-formula makes a formula longer, and a second set-formula on that output restores the original body
- **THEN** `rpt verify in.rpt final.rpt` reports zero changed records

#### Scenario: Formula in a subreport
- **WHEN** set-formula targets a formula in a subreport
- **THEN** the change lands only in that subreport's `Contents` stream

#### Scenario: Unknown target
- **WHEN** `--report`, `--object`, `--run` or `--formula` matches nothing
- **THEN** the command exits non-zero, lists the valid choices, and writes no file

### Requirement: Output file safety
The system SHALL NOT open the input file for writing. The system SHALL refuse to write to an output path that already exists unless `--force` is passed. The system SHALL refuse an output path that is the same file as the input, even with `--force`. A failed command SHALL NOT leave a partial output file behind.

#### Scenario: Existing output refused
- **WHEN** `out.rpt` already exists and the user runs `rpt roundtrip in.rpt out.rpt`
- **THEN** the command exits non-zero, says to pass `--force`, and `out.rpt` is unchanged

#### Scenario: Force overwrites
- **WHEN** `out.rpt` exists and the user passes `--force`
- **THEN** `out.rpt` is replaced

#### Scenario: Input unchanged
- **WHEN** any command runs, whether it succeeds or fails
- **THEN** the input file's bytes and modification time are unchanged

#### Scenario: Output equals input
- **WHEN** the user runs `rpt roundtrip a.rpt a.rpt --force`
- **THEN** the command exits non-zero and `a.rpt` is unchanged

### Requirement: Verify lists every change
`rpt verify <before> <after>` SHALL list:
- every stream path that was added or removed
- every stream whose bytes changed. A `Contents` stream whose bytes differ but whose decoded records are identical SHALL be labelled "re-encoded, records identical".
- for each `Contents` stream, every record that was added, removed or changed, with its report, record path and type
- for each changed record, whether the change is length-only

Verify SHALL exit 0 when no record differs and no non-`Contents` stream differs. It SHALL exit 1 otherwise, and 2 when either file cannot be read. Record text SHALL be printed only with `--show-text`.

#### Scenario: Identical files
- **WHEN** both files decode identically
- **THEN** verify prints "no record changes" and exits 0

#### Scenario: One edit
- **WHEN** after.rpt came from one `move`
- **THEN** verify prints one changed stream, one content-changed record and N length-only records, then exits 1

### Requirement: Batch run with two reports
`rpt batch <dir> <out-dir>` SHALL find every `.rpt` file under `<dir>`, recursively. For each file it SHALL run inspect, roundtrip, move, resize, set-text (longer and shorter), set-formula (longer, then shrink back to the original) and scrub, each on the main report and on the first subreport when one exists. Each operation SHALL be checked with verify.

It SHALL write each output under `<out-dir>`, mirroring the input's relative path. It SHALL then write:
- `SAVE_REPORT.md`, with one row per file and operation: PASS, FAIL or SKIP, plus a short reason
- `CHECKLIST.md`, with one row per output file, saying what to open and what to look for in Crystal Reports, and a blank pass/fail column for the user

Neither report SHALL contain any report text, formula body or field value. One file failing SHALL NOT stop the batch.

#### Scenario: Mixed folder
- **WHEN** `<dir>` holds two good reports, one truncated .rpt and one .txt file
- **THEN** batch processes the two good reports, records the truncated one as FAIL with its error, and ignores the .txt file
- **AND** it exits non-zero because there was a failure

#### Scenario: No text leaks into the reports
- **WHEN** batch runs on reports that contain Vietnamese patient-like text
- **THEN** neither SAVE_REPORT.md nor CHECKLIST.md contains any text-run content or formula body

#### Scenario: Operation not applicable
- **WHEN** a report has no text objects, no formulas or no subreports
- **THEN** the matching rows say SKIP with the reason, and do not count as failures

#### Scenario: Existing out-dir files
- **WHEN** an output file already exists in `<out-dir>`
- **THEN** batch refuses it unless `--force` is passed, the same as the single commands
