# rpt-scrub Specification

## Purpose

Make a copy of a .rpt that is safer to share for debugging: clear author metadata, and state plainly what the tool did not clean (including cached images), so a person still reviews the rest.

## Requirements

### Requirement: Cached images are reported, not blanked
`rpt scrub <in> <out>` SHALL leave every `zlibBLOB N` stream byte-identical. The payload of these streams is not zlib data and cannot be decoded yet (design.md D6). The manual-check warning SHALL give the number of `zlibBLOB` streams and say they were not blanked.

#### Scenario: Cached images present
- **WHEN** the user scrubs a report with one `zlibBLOB` stream
- **THEN** the output's `zlibBLOB` stream is byte-identical to the input's
- **AND** the warning says 1 cached image was not blanked

#### Scenario: No cached images
- **WHEN** the report has no `zlibBLOB` streams
- **THEN** the warning does not mention cached images, and metadata is still cleared

### Requirement: Clear author metadata
Scrub SHALL clear Author and Last-Saved-By in `SummaryInformation`. It SHALL cut every subreport re-import source path down to its bare file name.

#### Scenario: Author cleared
- **WHEN** the input's SummaryInformation has Author and Last-Saved-By set
- **THEN** both are empty in the output

#### Scenario: Re-import path shortened
- **WHEN** a subreport's re-import path is `C:\Users\someone\Reports\sub.rpt`
- **THEN** the output stores `sub.rpt`

#### Scenario: Nothing to clear
- **WHEN** the input has no author metadata and no re-import paths
- **THEN** scrub still writes the output, byte-identical to the input, and prints the warning

### Requirement: Manual-check warning
Scrub SHALL always print a warning, even when it finds nothing to change. The warning SHALL say that the following still need a manual check before sharing:
- static text objects
- formula bodies
- embedded pictures (`Embedding N` streams)
- cached images (`zlibBLOB N` streams)
- saved data

When the file has saved data (`SavedRecordsStream N` streams), embedded pictures or cached images, the warning SHALL also give their counts.

#### Scenario: Warning always shown
- **WHEN** scrub succeeds on any report
- **THEN** stderr contains the manual-check warning

#### Scenario: Saved data present
- **WHEN** the report has two `SavedRecordsStream` streams
- **THEN** the warning says the report contains saved data in 2 streams, and that scrub did not remove it

### Requirement: Scrub follows write safety rules
Scrub SHALL obey the output safety rules of `rpt-write`. Scrub SHALL NOT change any stream except `SummaryInformation` and the `Contents` streams that hold re-import path records. In those `Contents` streams, only the re-import path records SHALL change.

#### Scenario: Other streams untouched
- **WHEN** scrub runs
- **THEN** verify shows no changed streams outside SummaryInformation and the `Contents` streams holding re-import paths, and no changed records other than re-import path records
