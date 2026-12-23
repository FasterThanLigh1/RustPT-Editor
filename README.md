# RPT Designer

Edit Crystal Reports `.rpt` files without Crystal Reports. RPT Designer is a desktop editor with a live preview, and `rpt` is a command-line tool for the same edits. Every save is checked: the new file is re-opened and compared with the original, and it is written only if nothing changed except what you edited.

## Download

Get the latest version from the [Releases page](https://github.com/FasterThanLigh1/RustPT-Editor/releases/latest).

| System | File |
|---|---|
| Windows 10/11 (x64) | `RPT.Designer_<version>_x64-setup.exe` (or the `.msi`) |
| macOS (Apple Silicon) | `RPT.Designer_<version>_aarch64.dmg` |

The builds are unsigned, so the first launch shows a warning:
- **Windows:** SmartScreen says "Windows protected your PC". Choose More info › Run anyway.
- **macOS:** if the app is blocked, open System Settings › Privacy & Security and choose Open Anyway, or right-click the app › Open.

Windows 10 also needs the Microsoft WebView2 runtime. Windows 11 already has it.

## What the designer does

- **Design view** shows sections and objects the way Crystal Reports lays them out. Subreports open in their own tabs.
- **Preview** fills the report with data from an ADO.NET DataSet XML file and exports it to PDF.
- **Objects:** move, resize, align and nudge text objects, field headings and fields. Every other kind is locked.
- **Text:** edit the text of each line. Add a line after the selected one, delete a line (it asks first if the line holds a field), and set the line spacing of the whole object.
- **Formulas:** edit formula bodies. A formula check warns but does not block.
- **Sections:**
  - Drag a section's bottom edge to change its height.
  - Drag its label to reorder it within its area, or use Alt+↑ / Alt+↓.
  - Shift all of a section's objects up or down at once.
- **Undo and redo** every change.
- **Save As** never overwrites the open report. A summary lists what changed.
- **Languages:** English (default) and Vietnamese.

A subreport whose streams do not line up with the subreport list opens read-only.

## Build from source

Prerequisites, development runs, installers and releases are covered in [BUILD.md](BUILD.md). In short:

```sh
cd app && npm install && npm run tauri build   # installers under target/release/bundle/
cargo build --release                          # CLI: target/release/rpt
```

Tests:

```sh
./scripts/fetch-fixtures.sh      # public test reports from rpt-rs, hash-checked
cargo test
cd app && npx vue-tsc -b && npm test
```

`tests/fixtures/synthetic/` holds made-up DataSet XML for the public fixtures, written by `cargo run -p rpt-viewer --example make_synthetic_xml`.

## Command line

Positions and sizes are in twips (1440 = 1 inch). `--report` takes `main`, a subreport name, or its `Subdocument N` number, exactly as `inspect` prints them. Every command that writes:
- refuses an existing output unless you pass `--force`;
- never writes to the input;
- checks its own output before saving it.

```sh
rpt inspect report.rpt                     # reports, sections, objects, fonts, counts
rpt inspect report.rpt --show-text         # also text runs and formula bodies
rpt roundtrip in.rpt out.rpt               # re-encode every report, change nothing
rpt verify before.rpt after.rpt            # every changed stream and record; exit 0 = no record changes
rpt scrub in.rpt out.rpt                   # clear author metadata; prints what still needs a manual check
rpt batch reports/ out/                    # every operation on every .rpt; writes SAVE_REPORT.md and CHECKLIST.md
```

Objects and text:

```sh
rpt move in.rpt out.rpt --report main --object Text1 --left 1440 --top 720
rpt resize in.rpt out.rpt --report main --object Field2 --width 2880 --height 300
rpt set-text in.rpt out.rpt --report main --object Text1 --run 0 --text "Phiếu xét nghiệm"
rpt set-formula in.rpt out.rpt --report "Sub1" --formula @Total --text '{Orders.Amount} * 2'
rpt add-line in.rpt out.rpt --report main --object Text32 --after 4 --text "Dòng mới"   # lines count from 1
rpt delete-line in.rpt out.rpt --report main --object Text32 --line 4
rpt set-line-spacing in.rpt out.rpt --report main --object Text32 --multiple 1.5
```

Sections:

```sh
rpt resize-section in.rpt out.rpt --report main --section Section5 --height 900
rpt move-section in.rpt out.rpt --report main --section Section4 --before Section3   # or --after
rpt shift-section in.rpt out.rpt --report main --section Section5 --dy -60
```

Adding and deleting objects (command line only):

```sh
rpt duplicate in.rpt out.rpt --report main --object Text3 --left 1200 --top 360 [--name Copy1]
rpt add-text in.rpt out.rpt --report main --section Section1 --left 0 --top 0 --width 2880 --height 240 --text "Tổng cộng"
rpt add-field in.rpt out.rpt --report main --section Section3 --field product.sku --left 4000 --top 0 --width 1050 --height 240
rpt delete in.rpt out.rpt --report main --object Text4
rpt add-section in.rpt out.rpt --report main --after Section3 --height 300
```

- New objects copy an existing object's formatting:
  - `duplicate` copies the named text object;
  - `add-text` copies the first plain text object;
  - `add-field` copies the first database field object.
- `add-field` places only database fields the report already uses somewhere. An unknown field lists the choices.
- `delete` handles text, field heading, field, line and box objects. It refuses a field that a heading still points to.
- New names default to `Text<N>`, `<field><N>` or `Section<N>`, with the lowest free N.

Exit codes:
- 0 means success, or no differences for `verify`.
- 1 means differences, or a failed batch operation.
- 2 means an error.

## Privacy

- Real reports may contain patient data. Run `batch` on them only on your own machine. Never commit them or use them as test fixtures.
- Report text is printed only with `--show-text`. `SAVE_REPORT.md` and `CHECKLIST.md` never contain report text, only file, object and formula names.
- `scrub` clears only author metadata and re-import paths. It does **not** blank cached images (`zlibBLOB`), because their format is not decoded yet. Static text, formulas, embedded pictures and saved data still need a manual check before sharing.
- The app makes no network requests.

## Notes

- Requirements are in `openspec/specs/`. Past plans and decisions are in `openspec/changes/archive/`.
- The reader and writer come from [rpt-rs](https://github.com/MrSrsen/rpt-rs) (`rpt-reader`, MPL-2.0), pinned to commit `3f5beb5`. The test fixtures are downloaded from the same commit.
- `vendor/rpt-reader/` is a copy of that crate with one method made public, so records can be added and removed. `vendor/rpt-reader/PATCHES.md` has the diff and explains how to drop the copy.
- rpt-rs also ships a binary named `rpt`. Don't `cargo install` both on one machine.
