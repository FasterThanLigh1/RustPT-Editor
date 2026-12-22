## Context

The core crate (`rpt-save-spike`) already has the proven edit path. The rpt-viewer change adds the app; see proposal.md for motivation.
- **Opening:** `RptFile` holds the file bytes and one `ReportPart` per `Contents` stream. Subreports are decoded through a one-stream wrapper (spike D1).
- **Finding records:** `PartListing` finds each object's records by name. A `RecordAddress` is `{rtype, nth}`, the pre-order index per record type.
  - `records` (the 0x009e name and size record, and the 0x00be position record) is set only when the layout agrees with the model.
  - `text_runs` is set only when the runs agree with the model.
- **Editing:** `edit::{move_object, resize_object, set_text, set_formula}` patch fields with rpt-rs `patch_record_field` (checked), re-reading between fields. Each returns new bytes for one `Contents` stream.
- **Saving:** `save::write_output` writes to a temporary file, runs a check on the re-opened bytes, then renames. `verify::compare` diffs two files record by record (`ContentChanged` or `LengthOnly`, each with a `path` of steps). `expect_single_edit` allows exactly one edited record.
- **Viewer state:** the viewer keeps an `rpt_model::Report` decoded from the whole file, plus the last rendered preview.

Proven in Crystal Reports: moving and resizing one object, growing and shrinking a text run, and growing and restoring a formula, in the main report and in a subreport. Nothing else.

## Goals / Non-Goals

**Goals:**
- All editing state and rules in Rust, testable without a window. The frontend sends intents (move these objects to these positions) and draws what Rust returns.
- Every saved file passes the same kind of record-level check the spike used, extended to many edited records.
- Undo that is exact by construction.

**Non-Goals:**
- Adding, deleting or renaming objects. Moving objects between sections.
- Changing fonts, colours, borders or section heights, or moving locked kinds.
- Editing two documents at once. Saving over the open file.

## Decisions

### D1. A `session` module in the core crate owns the working copy
`src/session.rs` holds:

```
EditSession {
    original_path,
    original: RptFile,
    working: RptFile,
    undo: Vec<Step>,
    redo: Vec<Step>,
    edited: BTreeSet<(stream_path, RecordAddress)>,
}
Step { command: Command, before: Vec<u8>, after: Vec<u8> }
```

- `apply(command)` plans the patches on `working`, builds the new file bytes, re-opens them with `RptFile::from_bytes`, and only then pushes a `Step`.
- `undo` and `redo` swap in the stored bytes and re-open them. That makes undo byte-exact by construction (edit-history scenario 1).
- The stack is capped at 200 steps, which keeps memory bounded at roughly 2 × file size × 200 in the worst case.
- The viewer crate keeps one `EditSession` in its state, and derives its `Report` model and preview from `working.bytes`.
- *Alternatives:*
  - Replaying commands from the original on every change (rejected: slower, and every replay re-runs every patch).
  - Inverse commands (rejected: each edit would need a correct inverse; snapshots are trivially correct).
  - Keeping the stack in the frontend (rejected: the PO asked for it in Rust, and Rust must check every edit anyway).

### D2. Commands are batches of field patches
```
Command::Move    { part, objects: [(name, left, top)] }   // drag, nudge, align, X/Y
Command::Resize  { part, name, left, top, width, height } // handles, W/H; may also move
Command::SetText { part, name, run, text }
Command::SetFormula { part, formula, text }
```

- A new `edit::patch_records(part, &[(RecordAddress, &[(field, FieldEdit)])])` generalises `patch_fields` to several records in one part. It keeps the spike's rule of re-reading between field writes, then returns one `StreamReplacement`.
- `move_object`, `resize_object`, `set_text` and `set_formula` become thin callers of it, so the CLI keeps working unchanged.
- A `Resize` writes the position record only when left or top actually change.
- Before patching, a command is checked in Rust:
  - the part is editable (D6);
  - the object exists and is of a movable kind with `records`;
  - the run is a literal, editable run;
  - the bounds stay inside the section (proposal assumption 4);
  - the text has no NUL and no line break.

  A failed check returns a message and changes nothing.

### D3. The save check allows exactly the edited records
- `verify::expect_edits_only(comparison, &edited)` passes when all of these hold:
  - no stream other than the edited `Contents` streams changed;
  - no record was added or removed;
  - every `ContentChanged` record maps to an address in `edited`;
  - every `LengthOnly` record encloses at least one edited record.
- The mapping turns a `RecordChange.path` into a `RecordAddress` by walking the re-opened tree in pre-order, the same numbering `inspect` uses.
- Edited records that end up unchanged (moved, then moved back) are fine. The check is "subset of edited", not "equal to edited".
- `session.save_as(path)` calls `save::write_output(original_path, original.bytes, [the working Contents streams], path, force, check)`. So the existing temporary-file, re-open and rename path does the writing, and a failed check leaves nothing at the target.
- The target must not be the open file. `check_output_path` already refuses the same file, even with force.
- *Alternative:* comparing against the last saved state only (rejected: the whole session must be checked against the file that was opened).

### D4. The summary is a net diff of the original and working models
- After a successful save, `session.summary()` compares `PartListing::of` the original part with the saved part, for every part touched by `edited`, and lists only objects and formulas whose values differ:
  - position and size (rendered in the ruler unit by the frontend);
  - text runs as old and new text;
  - formulas as old and new body.
- Undone or reverted changes therefore vanish, and two moves of one object show once.
- The summary also carries the checked record count, as in "Re-opened and checked: 3 records changed as edited."
- Afterwards the session restarts from the saved file (proposal assumption 6).

### D5. Movability and editable runs come from the core and travel in the design model
- `DesignObject` gains `movable: bool` and `runs: [{ index, text, editable }]`. These come from the core crate's `PartListing` for the matching `ReportPart`:
  - **movable:** kind is Text, FieldHeading or Field, and `records.is_some()`;
  - **editable:** the run appears in `text_runs` and its stored text has no U+FFFD.
- Embedded field runs come from the model's paragraphs and are shown with `editable: false`.
- The frontend uses these flags only to enable controls. Rust re-checks every command (D2), so the trust boundary stays in Rust.

### D6. Viewer parts map to `RptFile` parts by position, guarded by names
- Viewer part 0 is the main report. Viewer part *i* is `whole.report().subreports[i-1]`, which `RptFile` labels with the same name when the subdocument count matches the subreport list.
- If the counts differ, `RptFile` falls back to "Subdocument N" labels. The viewer then marks every subreport part `editable: false` with the message "This subreport cannot be edited: its streams do not line up with the subreport list."

### D7. Formula check with `rpt_formula::validate_str`
- `check_formula(part, formula, text)` runs `validate_str(text, syntax, &ctx)`, with the formula's stored syntax and a `ValidationContext` built from the part's database fields, formulas, parameters and running totals.
- It returns `[{ severity, message, line, column }]`. Line and column come from the diagnostic span against the text.
- The frontend checks on input, debounced at 300 ms. Apply with errors asks "Apply anyway"; warnings never block.
- The check is advisory. `SetFormula` itself does not refuse a formula with errors, since the PO chose warn-and-confirm.

### D8. Frontend interaction model
- **`DesignView.vue`:**
  - pointer events on object elements start a move. Handles appear on selected movable objects, and resizing starts from a handle;
  - empty canvas starts the selection rectangle;
  - while dragging, the frontend moves its own copy and snaps and clamps with the same rules as Rust. On pointer-up it sends one `Move` or `Resize` command;
  - if Rust refuses, the frontend redraws from the returned model.
- **Snap:** grid = 1440 / 2.54 / 4 twips (cm mode) or 180 twips (in mode), measured from the section's top-left corner. Positions are rounded to the nearest grid line, and edges are clamped after snapping.
- **Commands return the new design model of the current part** plus `canUndo`, `canRedo` and `dirty`, so the view always reflects Rust's truth.
- **The preview** is re-rendered from the working copy on the next switch to Preview. The cached preview is dropped on every command.
- **`PropertiesPanel.vue`** sits on the right of the design view:
  - name, kind, X, Y, W and H inputs (applied on Enter or blur, as a `Move` or `Resize`);
  - the run list;
  - font, colour and border, read-only.

  The formula editor replaces the panel's content while a formula is open.
- **Keyboard:** arrows nudge; Cmd/Ctrl+Z undoes; Shift+Cmd+Z or Ctrl+Y redoes; Cmd/Ctrl+Shift+S is Save As; Esc clears the selection or closes the formula editor. Keys are ignored while an input has focus.
- **Unsaved guard:**
  - Tauri's `onCloseRequested` prevents a close while `dirty` and asks with the dialog plugin's `ask`;
  - Open and Recent ask the same way before calling `open_report`.
- **UI rules from CLAUDE.md:** no new decoration. The align menu is a plain `<select>`-style menu in the toolbar.

## Risks / Trade-offs

- **Every command re-opens the file** (`RptFile::from_bytes` decodes all parts), and `patch_records` re-reads between fields. An align of 20 objects means about 40 re-reads of one part. → Measure on the public fixtures in task 2.6. `shortcut: re-read after each field as the spike did, batch the fields of one record if aligning 20 objects takes over a second`.
- **Snapshot memory:** large files with many steps use memory. → The stack is capped at 200 steps; a 2 MB report peaks around 800 MB in the worst case. `shortcut: whole-file snapshots, store only the changed Contents stream if real reports are large`.
- **Movability is wider than what was strictly proven** for some objects: Field objects were proven only when the spike's first editable object happened to be a field. → The PO's gate edits three real reports and confirms them in Crystal Reports, covering text, field headings and fields. If one kind fails, it is turned off with one line in D5.
- **The frontend and Rust use the same snap and clamp rules**, which could drift. → Rust clamps and refuses authoritatively. The frontend copy only gives smooth dragging; the model Rust returns is what gets drawn.
- **Formula checker false positives.** → Warn-and-confirm (D7) keeps valid formulas savable.
- **Archive order:** this change modifies `viewer-shell`, which reaches the main specs only when rpt-viewer is archived. → Archive rpt-viewer before archiving this change.

## Migration Plan

Nothing to migrate. Settings gain a `snap` flag with default on. The CLI is unchanged in behaviour; its edit functions now call `patch_records`, and its existing tests must still pass.
