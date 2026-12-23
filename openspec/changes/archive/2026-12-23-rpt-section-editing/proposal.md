## Why

Sections cannot be changed at all today, so a report whose layout needs more room cannot be fixed in RPT Designer. Example: in `example/d_donthuocb.rpt`, Page Footer b is 750 twips high and its text object already fills it. The fifth "Lưu ý" line is cut off and nothing in the app can give it room. In the Crystal Reports designer the user drags the section's bottom edge. The PO wants the same, by dragging, plus reordering and shifting sections.

## What Changes

- **Resize a section:** drag the bottom edge of a section band to change its height, or type it in the properties panel. A section cannot shrink above the bottom of its lowest object. Page header plus page footer cannot exceed the printable page height.
- **Reorder a section within its area:** drag a section's label in the left gutter up or down among the sections of the same area (e.g. Group Header #1a ↔ #1b, Details a ↔ b). Dropping it into another area is refused, as in Crystal. Alt+↑ / Alt+↓ does the same for keyboard users.
- **Shift a section's content:** select every object in a section (gutter right-click › Select All in Section) and drag or nudge them together. This one edit moves every object in the section, including lines, boxes, pictures and subreports that cannot be moved on their own.
- **Undo and save:** each of these edits is one undo step, appears in the Save As summary, and passes the existing re-open check.
- **CLI first:** three new commands, `rpt resize-section`, `rpt move-section` and `rpt shift-section`, prove the file changes.
  - Phase 1 is the commands, their checks and tests.
  - Phase 1 ends at a **[USER] gate**: the PO opens the saved files in Crystal Reports and confirms they look right.
  - Phase 2, the drag UI, starts only after the gate passes.
- Object editing is unchanged. Lines, boxes, pictures and subreports stay locked when selected on their own.

## Capabilities

### New Capabilities
- `section-editing`: selecting a section in the designer, resizing it by dragging its bottom edge or typing a height, reordering it within its area by dragging its label or with Alt+arrows, and shifting all of its objects together.

### Modified Capabilities
- `rpt-structure`: adds the `resize-section`, `move-section` and `shift-section` commands and the checks each output must pass.
- `edit-history`: section resize, move and shift become undoable commands.
- `save-as`: validation accepts a section run moved within its area and the counts, codes and references such a move requires. The change summary lists section changes.

## Impact

- **Rust core (`src/`):**
  - `session.rs`: new `Command` variants and save-check expectations.
  - `structure.rs`: moving section runs and renumbering section codes and line/box end sections.
  - `inspect.rs`: section listings.
  - `main.rs`: three new subcommands.
  - `tests/`: tests on public fixtures.
- **App (`app/`):**
  - `commands.rs`: new commands.
  - `design_model.rs`: section names, areas and limits.
  - `DesignView.vue`: bottom-edge resize handle, gutter drag with a drop line, section selection.
  - `PropertiesPanel.vue`: section height.
  - `App.vue`, `menu.rs`: Format › Section menu, context menu, shortcuts.
  - `messages.ts`: EN and VI text.
- **No new dependencies.**
- **Fixtures:** public fixtures and synthetic data only. `example/d_donthuocb.rpt` may be used, as permitted on 2026-12-22. No other Hsoft file is read.
