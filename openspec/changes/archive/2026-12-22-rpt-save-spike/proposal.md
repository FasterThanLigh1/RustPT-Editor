## Why

A .rpt editor is only worth building if we can save files that Crystal Reports still opens. Today we can't show that. This spike answers the question with a command-line tool before any UI work starts. If Crystal Reports rejects our files, we find out now, while the cost is a CLI and not a whole editor.

## What Changes

- Add a new Rust package with a library and a CLI binary named `rpt`. There is no UI.
- `rpt inspect`: decode the main report and every subreport, then list sections, objects, positions, sizes, fonts, and formula and text counts. Text and formula bodies appear only with `--show-text`.
- `rpt roundtrip`, `move`, `resize`, `set-text`, `set-formula`: write an edited copy to a new file. Edits work in the root `Contents` stream and in every `Subdocument N/Contents` stream. A stream may grow or shrink, and every stream we did not touch stays byte-identical.
- `rpt scrub`: clear author metadata and re-import paths. Always print a warning that static text, formulas, embedded pictures (`Embedding N`), cached images (`zlibBLOB N`) and saved data still need a manual check. Blanking cached images was dropped from this spike: their payload is not zlib, and rpt-rs can't decode it (design.md D6).
- `rpt verify <before> <after>`: list every changed stream and every changed decoded record. Mark records whose only change is a length field.
- `rpt batch <dir> <out-dir>`: run every operation on every .rpt file. Write `SAVE_REPORT.md` (pass/fail results only, never report text) and `CHECKLIST.md` (what to check by hand in Crystal Reports).
- Safety rules: the input file is never opened for writing. An existing output file is refused unless `--force` is passed. Damaged, truncated and non-.rpt input gives a clear error, never a panic.
- Out of scope: any UI, rendering, adding or deleting objects, database access.

## Capabilities

### New Capabilities
- `rpt-read`: open a .rpt, decode the main report and its subreports, and list their structure, layout, fonts, text and formulas. Reject bad input with a clear error.
- `rpt-write`: save an edited report to a new file (roundtrip, move, resize, set-text, set-formula), with the byte-identical and minimal-change guarantees. Also covers `verify` and `batch` with its two reports.
- `rpt-scrub`: clear author metadata, and warn about what is left to check by hand, including cached images that are not blanked.

### Modified Capabilities
None. There are no existing specs.

## Impact

- **New code:** a Cargo package in the project root that builds a library and the `rpt` binary.
- **New dependency:** the `rpt-reader` crate from github.com/MrSrsen/rpt-rs (MPL-2.0), pinned to commit `3f5beb51dd34d36c4a4326280d25f473b44889d1`. It needs Rust 1.92 or later; Rust 1.100 is installed. design.md compares this with vendoring the code or writing our own.
- **Fallback:** if Crystal Reports rejects our files, the plan B is SAP's Java SDK (Crystal Reports for Eclipse / JRC). design.md covers it.
- **Final gate [USER]:** you run `rpt batch` on your real reports, open the results in Crystal Reports on Windows, and record pass or fail for each file and operation in `CHECKLIST.md`.

## Assumptions

1. "rpt-forge" in the request means **MrSrsen/rpt-rs**, as you confirmed. The specs use that name.
2. **Target engines:** the Crystal Reports designer 2016–2025 and the Crystal Reports runtime for Visual Studio (.NET) that the Hsoft application uses. Older engines (8.5, XI, 2008) are not targets.
3. **Fixtures:** tests use a few public fixtures from rpt-rs at the pinned commit, downloaded by a script and not committed, plus small synthetic reports you build in Crystal Reports. Your synthetic reports contain fake Vietnamese text, at least one subreport, one text object, one formula and one cached picture.
4. **Real reports stay private.** The reports under `~/Downloads/Hsoft_UAT/` may contain patient data. They are never committed, never used as test fixtures, and never opened by the agent, not even through `inspect`. Only you run `batch` on them. This follows the organisation's no-PII rule.
5. **"Untouched stream byte-identical"** means the decoded content of each CFB stream. The container's sector layout may change. A stream we edit is re-compressed, so its raw bytes change. For an edited stream, "unchanged" is judged on decoded records.
6. **Reusing the IV:** an edited `Contents` stream is re-encrypted with its original IV, as rpt-rs does. The key is a constant built into Crystal Reports, so reusing the IV costs no secrecy. It also keeps the stream header unchanged.
7. **Selectors:** `--report` takes `main`, a subreport name, or the `Subdocument N` index, as printed by `inspect`. `--object` takes the object name, such as `Text3`. `--run` is the 0-based index of a run inside a text object. `--formula` takes the formula name, with or without the `@`. Positions and sizes are in twips (1/1440 inch), the format's own unit.
8. **Scrub scope:** scrub clears `SummaryInformation` Author and Last-Saved-By, and cuts re-import source paths down to the bare file name. Scrub does not remove saved data (`SavedRecordsStream N`). It detects saved data and warns, because saved rows are likely the biggest leak.
9. **Formula edits:** batch makes a formula longer by appending a Vietnamese comment in that formula's own comment syntax, so the report still runs. It makes the formula shorter by restoring the original body.
10. **Encoding:** the encoding of text and formula strings (UTF-16LE or a code page) is not documented upstream. The first task measures it. If the format can't store a character, `set-text` refuses with a clear error. It never writes `?` in its place.
