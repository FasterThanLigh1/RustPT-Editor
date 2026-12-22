## 1. Core: patching and checking several records

- [x] 1.1 Add `edit::patch_records(part, &[(RecordAddress, &[(field, FieldEdit)])])`, keeping the re-read between field writes; make `move_object`, `resize_object`, `set_text` and `set_formula` call it; the existing CLI tests still pass
- [x] 1.2 Add `verify::expect_edits_only(comparison, &edited)`: only edited streams changed, no records added or removed, every content change maps (by pre-order address) to an edited record, and every length-only change encloses one; unit tests for pass, a stray record, and an edited record left unchanged
- [x] 1.3 Add an `Expectation::EditsOnly` variant using it

## 2. Core: edit session

- [x] 2.1 `src/session.rs`: `EditSession::open(path)` with the original and working `RptFile`, the undo and redo stacks of `Step { command, before, after }` (capped at 200), and the edited-record set
- [x] 2.2 `Command::{Move, Resize, SetText, SetFormula}` with Rust-side checks: editable part, existing object, movable kind with records, literal editable run, bounds inside the section, no NUL or line break; refused commands change nothing; unit tests for each refusal (including a locked line and a box)
- [x] 2.3 `apply`, `undo`, `redo`: undo after any sequence gives byte-identical working bytes; a new command clears redo; unit tests on `02_product_catalog.rpt` and on a subreport of `22_shared_variables.rpt`
- [x] 2.4 `save_as(path)` through `save::write_output` with `EditsOnly`; refuses the open file's path; switches the session to the saved file and clears the history; unit tests: a validated save re-opens with the new values, a save without edits keeps the records identical, the same path is refused
- [x] 2.5 `summary()`: net per-object and per-formula differences (position, size, runs, formula body) between the original and the saved parts, plus the checked record count; unit test that two moves of one object list it once and an undone change is not listed
- [x] 2.6 Time a 20-object align and a 50-step undo on the public fixtures and note the numbers in the task summary; batch the field writes only if an align takes over a second

## 3. Viewer backend

- [x] 3.1 Hold an `EditSession` in the viewer state; derive the `Report` model and the preview from the working bytes; drop the cached preview on every command
- [x] 3.2 Extend `DesignObject` with `movable` and `runs: [{ index, text, editable }]`, and each part with `editable` plus a message (D6); unit tests over the public fixtures
- [x] 3.3 Commands `move_objects`, `resize_object`, `set_text_run`, `set_formula`, `undo`, `redo`: each returns the part's design model plus `canUndo`, `canRedo` and `dirty`
- [x] 3.4 Command `check_formula`: `rpt_formula::validate_str` with the formula's syntax and a context of the part's fields, formulas, parameters and running totals; returns severity, message, line and column; unit tests for a clean formula, a syntax error and an unknown field
- [x] 3.5 Command `save_as(path)` returning the summary, or the validation error; settings gain a `snap` flag (default on)
- [x] 3.6 Update the read-only test: the original file's bytes and modification time are unchanged after edits and Save As to another path

## 4. Frontend: selection and moving

- [x] 4.1 Selection in `DesignView.vue`: click, Shift/Cmd/Ctrl-click toggle, rectangle selection on empty canvas, Esc and empty-click to clear; the reference object gets filled handles, the others hollow; locked objects show a lock icon when selected
- [x] 4.2 Drag to move the selected movable objects, with snap and clamping matching the Rust rules; one `move_objects` on pointer-up; redraw from the returned model
- [x] 4.3 Eight resize handles on a single selected movable object; one `resize_object` on pointer-up
- [x] 4.4 Toolbar: snap toggle (remembered), an Align menu (Lefts, Centres, Rights, Tops, Middles, Bottoms; enabled with two or more selected), Undo and Redo buttons with their enabled state
- [x] 4.5 Keyboard: arrow nudge (grid step or 15 twips), Cmd/Ctrl+Z, Shift+Cmd+Z / Ctrl+Y, Cmd/Ctrl+Shift+S, Esc; ignored while an input has focus

## 5. Frontend: properties, text and formulas

- [x] 5.1 `PropertiesPanel.vue`: name and kind, X, Y, W and H in the ruler unit (editable only for movable objects, applied on Enter or blur, with the refusal message shown), font, colour and border read-only
- [x] 5.2 Run list in the panel: literal runs as single-line inputs, embedded and non-editable runs read-only, line breaks and NUL refused with a message; double-clicking a text object focuses its first literal run
- [x] 5.3 Formula editor opened from the field explorer: monospace text area, syntax label, debounced check listing errors and warnings with line and column, Apply (with an "Apply anyway" confirmation when errors are listed) and Cancel
- [x] 5.4 A read-only message for subreport parts that cannot be edited

## 6. Frontend: saving

- [x] 6.1 Save As button and shortcut: a save dialog defaulting to `<name>-edited.rpt`, a refusal message for the open file's path, and the validation error shown when the save fails
- [x] 6.2 Summary dialog after a successful save: changes grouped by report part, with old and new values in the ruler unit and the "re-opened and checked" line
- [x] 6.3 A dot in the window title while dirty; discard prompts on Open, Recent and window close (`onCloseRequested` plus the dialog plugin's `ask`)

## 7. Checks

- [x] 7.1 `cargo test`, `cargo clippy --all-targets`, `npx vue-tsc -b` and `npm run tauri build` on macOS, all clean
- [x] 7.2 Agent smoke run with public fixtures only (browser harness with real backend JSON, as in rpt-viewer): select, multi-select, drag, resize, snap, align, nudge, edit a run, edit a formula with an error, undo and redo, then Save As; for each output, check that the batch's `verify` comparison shows only the edited records
- [x] 7.3 Run the spike's `rpt verify` on three saved public-fixture outputs and record the results
  - Result (2026-12-22): commands recorded from the UI smoke run, replayed through `EditSession` and saved. `rpt verify` lists only the edited records: 02_product_catalog (5 position/size records, 1 text run, 1 formula), 22_shared_variables (only `Subdocument 1/Contents`: 3 position/size records, 1 formula), SportsTeams (1 text run, 1 size). Moving the locked `Subreport1` was refused.
- [x] 7.4 Update `README.md` and `BUILD.md` where editing changes anything
- [x] 7.5 `openspec validate rpt-basic-editing --strict` passes

## 8. Final gate [USER]

- [x] 8.1 [USER] On a Mac, edit three real reports (move, resize, align, a text run and a formula in each, including at least one subreport) and save each with Save As
- [x] 8.2 [USER] Open the three saved reports in Crystal Reports on Windows and record pass or fail per report and per edit
