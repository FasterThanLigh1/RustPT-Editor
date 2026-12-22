## Why

rpt-viewer passed the PO's comparison with Crystal Reports on macOS and Windows, and rpt-save-spike proved in Crystal Reports that four edits save correctly: move, resize, set a text run, and set a formula. This change turns those proven edits into editing in the desktop app, so reports can be adjusted on a Mac and then opened in Crystal Reports on Windows. It enables nothing that has not passed a save test.

## What Changes

- **Selecting objects:** click to select. Shift-click (or Cmd-click on macOS, Ctrl-click on Windows) adds or removes an object. Dragging on empty canvas draws a selection rectangle. Esc clears the selection.
- **Moving and resizing:** objects move by dragging and resize with eight handles. Snap to grid is on by default and can be toggled; the grid is the ruler's minor tick (0.25 cm or 1/8 in). Align lefts, centres, rights, tops, middles or bottoms to the reference object. Arrow keys nudge the selection.
- **Which objects move:** only text objects, field headings and field objects can move or resize. Every other kind (lines, boxes, pictures, subreports, charts, cross-tabs and unsupported objects) stays locked and shows a lock icon when selected. Objects stay inside their own section; moving an object to another section is out of scope.
- **Properties panel** for the selected object:
  - name and kind, read-only;
  - X, Y, width and height in the ruler unit, editable for movable objects;
  - each literal text run, editable; embedded field references are shown read-only;
  - font, colour and border, read-only.
- **Formula editing:** selecting a formula in the field explorer opens an editor in the formula's own syntax (Crystal or Basic) with a syntax check. Errors are listed with their position. A formula with errors can still be applied after a second confirmation.
- **Undo and redo:** every change is one command on a stack kept in Rust. One drag, one nudge, one align, one property edit or one formula edit is one step. Cmd/Ctrl+Z undoes; Shift+Cmd+Z (macOS) or Ctrl+Y (Windows) redoes.
- **Live view:** the design view and the preview show the unsaved edits.
- **Save As:**
  - The app re-opens the written file and checks that only the edited records (and the lengths of the records enclosing them) changed. Only then does it replace the target file.
  - It refuses to overwrite the file that is open.
  - Afterwards it shows a summary of every change, from the original value to the new value.
- **Unsaved changes:** opening another file or closing the window asks before discarding them.
- **Subreports:** everything above works the same inside subreports.
- **Unchanged:** the `rpt` CLI, and the viewer features from rpt-viewer.

## Capabilities

### New Capabilities
- `object-editing`: selection, multi-select, drag, resize, snap, align, nudge, locked kinds, and position and size in the properties panel.
- `text-formula-editing`: editing literal text runs and formulas, and the formula syntax check.
- `edit-history`: the undo and redo command stack.
- `save-as`: Save As with validation after writing, the change summary, and the unsaved-changes guard.

### Modified Capabilities
- `viewer-shell`: "Viewing never modifies files" becomes "The open report is never modified". The app may now write a new report file, but only through Save As to a path the user picks, never to the open file.

## Impact

- **Core crate:**
  - a new `session` module: the working copy, the command stack and Save As;
  - `edit.rs` gains patching of several records in one step;
  - `verify.rs` gains a check that allows a set of edited records.
- **Viewer crate:** new commands for move, resize, set text, set formula, check formula, undo, redo and Save As. The design model marks which objects are movable and which text runs are editable.
- **Frontend:** selection, drag and resize handles, an align menu, a snap toggle, `PropertiesPanel.vue`, a formula editor, Undo and Redo, Save As, a summary dialog and the unsaved-changes prompts.
- **Dependencies:** none new. Formula checking uses `rpt-formula`'s `validate_str`, already a dependency.
- **Privacy:** unchanged. Tests use only public fixtures. The PO's real reports are edited only by the PO.

## Assumptions (for the PO to confirm when approving)

1. **Snap grid:** the ruler's minor tick, 0.25 cm (about 142 twips) or 1/8 in (180 twips). Snap is on by default and the setting is remembered.
2. **Nudge:** an arrow key moves one grid step when snap is on, otherwise 15 twips (one pixel at 100%). Each key press is one undo step.
3. **Align reference:** the most recently clicked object, drawn with filled handles. Locked objects can be the reference but never move.
4. **Section bounds:** a move or resize is clamped so the object stays within its section, from 0 to the page width and from 0 to the section height. Rust refuses anything outside, whatever the UI sends.
5. **Text runs:** each literal run is edited as a single line. New lines are not accepted, because a paragraph break is a separate record that has not passed a save test.
6. **After Save As:** the app switches to the saved file, clears the undo history and keeps the original file untouched. The summary stays available until the next edit.
7. **Subreports** can be edited only when the file's subdocuments line up with the subreport list. That was true for every file in the spike. When they don't, the subreport is shown read-only with a message.
8. **Rename, font, colour, border and section changes** stay read-only. Each needs its own save test first.
