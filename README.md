# rpt: save-spike for Crystal Reports `.rpt` files

A command-line spike that proves we can edit and save `.rpt` files without Crystal Reports. Whether Crystal Reports *accepts* the files is decided by the final gate: you open the batch output in Crystal Reports on Windows. The plan and decisions are in `openspec/changes/rpt-save-spike/`.

## Build and test

```sh
cargo build --release            # binary: target/release/rpt
./scripts/fetch-fixtures.sh      # public test reports from rpt-rs, hash-checked
cargo test
```

## Viewer

`app/` holds RPT Viewer, a desktop app (Tauri 2 + Vue 3). It shows a report's design view and a page preview with data from an ADO.NET DataSet XML file, and exports the preview to PDF. Build steps for macOS and Windows are in `BUILD.md`.

It also does basic editing, limited to what passed a save test in Crystal Reports:
- Move, resize, align and nudge text objects, field headings and fields. Every other kind is locked.
- Edit literal text runs (single line) and formula bodies, with a formula check that warns but does not block.
- Undo and redo every change.
- Save As writes a new file only after re-opening it and checking that only the edited records changed. It never writes to the open report or an XML file.

Subreports are edited the same way, unless their streams do not line up with the subreport list; then they open read-only.

`tests/fixtures/synthetic/` holds made-up DataSet XML for the public fixtures, written by `cargo run -p rpt-viewer --example make_synthetic_xml`.

## Commands

Positions and sizes are in twips (1440 = 1 inch). `--report` takes `main`, a subreport name, or its `Subdocument N` number, exactly as `inspect` prints them. Every command that writes refuses an existing output unless you pass `--force`, never writes to the input, and checks its own output before saving it.

```sh
rpt inspect report.rpt                     # reports, sections, objects, fonts, counts
rpt inspect report.rpt --show-text         # also text runs and formula bodies
rpt roundtrip in.rpt out.rpt               # re-encode every report, change nothing
rpt move in.rpt out.rpt --report main --object Text1 --left 1440 --top 720
rpt resize in.rpt out.rpt --report main --object Field2 --width 2880 --height 300
rpt set-text in.rpt out.rpt --report main --object Text1 --run 0 --text "Phiếu xét nghiệm"
rpt set-formula in.rpt out.rpt --report "Sub1" --formula @Total --text '{Orders.Amount} * 2'
rpt scrub in.rpt out.rpt                   # clear author metadata; prints what still needs a manual check
rpt verify before.rpt after.rpt            # every changed stream and record; exit 0 = no record changes
rpt batch reports/ out/                    # all of the above on every .rpt; writes SAVE_REPORT.md and CHECKLIST.md
```

### Adding and deleting objects (spike)

Not yet confirmed in Crystal Reports: `scripts/structure-gate.sh` writes the five gate files and a checklist to `out/structure/`. The plan is in `openspec/changes/rpt-add-objects-spike/`.

```sh
rpt duplicate in.rpt out.rpt --report main --object Text3 --left 1200 --top 360 [--name Copy1]
rpt add-text in.rpt out.rpt --report main --section Section1 --left 0 --top 0 --width 2880 --height 240 --text "Tổng cộng"
rpt add-field in.rpt out.rpt --report main --section Section3 --field product.sku --left 4000 --top 0 --width 1050 --height 240
rpt delete in.rpt out.rpt --report main --object Text4
rpt add-section in.rpt out.rpt --report main --after Section3 --height 300
```

- New objects copy an existing object's formatting: `duplicate` copies the named text object, `add-text` the first plain text object, and `add-field` the first database field object.
- `add-field` places only database fields the report already uses somewhere. An unknown field lists the choices.
- `delete` handles text, field heading, field, line and box objects. It refuses a field that a heading still points to.
- New names default to `Text<N>`, `<field><N>` or `Section<N>` with the lowest free N.

Exit codes: 0 is success (or no differences, for `verify`), 1 means differences or a failed batch operation, 2 means an error.

## Privacy

- Real reports may contain patient data. Run `batch` on them only on your own machine. Never commit them or use them as test fixtures.
- Report text is printed only with `--show-text`. `SAVE_REPORT.md` and `CHECKLIST.md` never contain report text, only file, object and formula names.
- `scrub` clears only author metadata and re-import paths. Cached images (`zlibBLOB`) are **not** blanked, because their format is not decoded yet. Static text, formulas, embedded pictures and saved data still need a manual check before sharing.

## Notes

- The reader and writer come from [rpt-rs](https://github.com/MrSrsen/rpt-rs) (`rpt-reader`, MPL-2.0), pinned to commit `3f5beb5`. The test fixtures are downloaded from the same commit.
- `vendor/rpt-reader/` is a copy of that crate with one method made public, so records can be added and removed. `vendor/rpt-reader/PATCHES.md` has the diff and how to drop the copy.
- rpt-rs also ships a binary named `rpt`. Don't `cargo install` both on one machine.
