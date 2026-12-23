## Context

The motivation is in proposal.md, under Why. The record layout below was learned in `rpt-add-objects-spike`; its design.md has the details.

- **Records:** the layout of a report part is a flat run of top-level records in `Contents`.
  - An area record `0x008a` holds `section_count` and is followed by its sections.
  - Each section is a run: a band record (odd code `0x8d`–`0x99`) nesting the `0x008c` Section record (`height`, `object_count`, `name`), then the `0x009d` section code, the `0x00ff` format records, the section's objects, and the band close.
- **Section code `0x009d`:** the section's index within its area, a big-endian u16 with no field table. `add-section` already writes it directly.
- **Line and box ends:** a line or box (`DrawingObject`) names the section it ends in by **layout** index (`end_section_index`), not by storage order. `add-section` already renumbers these.
- **What the session can write today:** `EditSession` patches object positions, text and formulas, keeping byte snapshots for undo. Save As accepts only records the session edited; no record may be added, removed or reordered.
- **What can move today:** only text, field heading and field objects are proven movable.

## Goals / Non-Goals

**Goals:**
- Section height, order within an area, and whole-section vertical shift, each a single undoable command.
- Each command is proven on the CLI and confirmed in Crystal Reports before any UI work.

**Non-Goals:**
- Moving a section to another area.
- Adding, deleting or suppressing sections in the app.
- Editing section format: New Page Before, Keep Together, colours.
- Moving or resizing lines, boxes, pictures or subreports on their own.
- Changing page size or margins.

## Decisions

### D1. Section height is a field patch on the Section record
`resize-section` patches `height` on the section's `0x008c` record through `patch_record_field`. The spike confirmed this record round-trips exactly. This is one content change, so the existing Save As check accepts it once the session lists it as an edited record.

Alternative rejected: rebuilding the section run. It is more bytes at risk for a single integer.

**Limits:**
- **Lowest allowed height:** the largest `top + height` among the section's objects, plus the end y of every line or box that ends in it.
- **Page budget:** for a page header or page footer, the page height minus the top and bottom margins, minus every other page header and page footer section's height. This uses rpt-model's page setup.
- **Where limits are computed:** `design_model` computes both limits once per part and sends them to the app. The core checks them again on every command, so the UI clamps and the backend refuses with the same numbers.

### D2. A section moves as one byte-identical run
`move-section` cuts the section's whole run (band record through band close) and splices it back before or after the target run.
- The target must sit under the same area record. Otherwise the move is refused.
- After the splice, every `0x009d` in the area is rewritten to 0, 1, 2, … in the new order. These are two direct bytes each, read back as in `add-section`. An area whose codes are not already 0…n is refused.
- Every `DrawingObject.end_section_index` is recomputed from the section **name** it pointed to before. The layout order is taken from rpt-model after the move, the same mapping `add-section` uses.
- A line or box whose end section would come before its start section is refused.
- Conditional formulas, format records and objects need no changes, because they live inside the run.

Alternatives rejected:
- Swapping the contents of two section records: names, formats and objects would all need rewriting.
- Editing only the area order: no such field exists; order is storage order.

### D3. Shift writes every object's position, or refuses
`shift-section` adds `dy` to the top of each object's `ObjectPosition` record, for every kind. For lines and boxes it also adds `dy` to the end y in `DrawingObject`.

Phase 1 first lists, on all fixtures, which kinds have a position record that round-trips exactly, and finds the `DrawingObject` end-y field. A kind that fails is refused by name, and the spec allows that ("any other kind whose position the command can write").

A line or box that ends in another section is refused, because shifting only its start would bend it.

**Finding (task 1.2):**
- On the four public fixtures and `example/d_donthuocb.rpt`, every object of every kind has a position record that agrees with the model and can be patched: Text, Field, FieldHeading, Line, Box, Picture, Subreport, BlobField and Chart. No kind is refused.
- The end y of a line or box is the `bottom` field of `DrawingObject` (`0x00a9`). It is measured in twips from the top of the end section, and it patches and reads back.
- A sweep test resizes, shifts and moves every section of every fixture through the save check. The only refusals come from the stated rules:
  - a section whose objects already touch its top and bottom;
  - `Box2` in `Top5USAsubCanada.rpt`, which spans from `TSection4` into `TSection6`.

Alternative rejected: making lines, boxes, pictures and subreports individually movable. That is a wider promise than the PO asked for, and it would change object-editing.

### D4. Three new session commands, undone by snapshot
- New variants: `Command::ResizeSection { part, section, height }`, `Command::MoveSection { part, section, place }` and `Command::ShiftSection { part, section, dy }`.
- **Planning:** each plans its patches through the same `structure.rs` and `session.rs` code the CLI uses. The CLI and the app therefore share one implementation and one set of checks.
- **Undo:** works unchanged, because `Step` keeps the part's bytes before and after.
- **Change summary:** `EditSession` records which sections were resized, moved or shifted so the summary can list them. A shift is listed as position changes of its objects.

### D5. "Moved" becomes a known kind of difference
`verify` and the Save As comparison align records in two passes, so a moved run currently shows up as removed plus added.
- A third pass pairs a removed run with an added run that has the same bytes, apart from the `0x009d` code, under the same area. Such a pair is reported as **moved**.
- The Save As check accepts a moved run only for a section the session moved.
- It accepts content changes only in records the commands edit (D1–D3).
- Everything else still fails the check, as today.

### D6. Drag interactions in the designer
These follow the Crystal designer.
- **Selecting a section:** the app keeps a `selectedSection` (part and name) beside the object selection. Selecting one clears the other.
- **Resize zone:** a band-wide element along the bottom of each section row, 5 px tall at minimum.
  - Dragging it updates a local preview height, snapped and clamped with D1's limits.
  - On release it sends one `resize_section` command.
  - Sections below the dragged one move because the layout is in normal flow.
- **Reorder:** a pointer drag on a gutter label.
  - It starts after a 3 px threshold, the same as object drags.
  - The drop place comes from the midpoints of the section rows in the same area. Other areas show `cursor: not-allowed` and no drop line.
  - On release it sends one `move_section`.
  - Alt+↑ / Alt+↓ and the Format › Section menu items send the same command for keyboard users.
- **Shift:**
  - A drag or ↑/↓ nudge sends `shift_section` instead of `move_objects` when the selection's object set equals one section's object set.
  - Only the vertical part of a drag is used.
  - "Select All in Section" lives in a gutter context menu, reusing the existing context-menu component.
- **Section labels:** "Group Header #1a", "#1b" and so on are recomputed from position. After a move they re-letter, as in Crystal.

### D7. CLI shape mirrors `add-section`
- Commands: `--report`, `--section`, `--height`, `--before` / `--after`, `--dy`.
- Section names are taken exactly as `inspect` prints them.
- Each command prints one line, e.g. `moved GroupHeaderSection5 before GroupHeaderSection1`.
- Output safety (`--force`, input refused as output) reuses the existing code.

## Risks / Trade-offs

- **Crystal may reference section order somewhere else** (a stream or record outside the run), so a byte-correct move still renders wrongly. → The [USER] gate opens each moved fixture in Crystal Reports: design view, preview and print. The phase 1 checks compare `inspect` of the whole part before and after.
- **The layout-index remap is wrong for some report shape** (multi-section groups, zero-height sections). → Tests on `22_shared_variables` (a two-section area) and on `example/d_donthuocb.rpt` (four sections per group header and footer, many zero-height). The listing check compares every line's and box's end section **by name**.
- **The line or box end-y field does not round-trip.** → Then `shift-section` refuses sections with lines or boxes, as the spec allows. The gate result tells the PO which kinds shift.
- **A whole-section selection is detected implicitly.** A user who happens to select all objects of a section by rectangle gets a shift, not a move. → This is the same visible result for movable objects; it differs only in that locked ones come along, which is the stated intent. The properties panel says "All objects in Page Footer b" so it is visible.
- **The page budget uses rpt-model's margins,** which might differ from what Crystal shows for a printer-specific page. → The core refuses only beyond the budget; the gate checks a page footer grown to near the limit.

## Migration Plan

There is nothing to migrate: files are only changed through Save As to a new path. To roll back, remove the three subcommands and the three `Command` variants, and the UI pieces in phase 2.

## Open Questions

- Does Crystal Reports cap a single section's height, other than the page budget? To be answered at the [USER] gate by growing a details section to 20 in. If there is a cap, it becomes one more limit in D1, without changing the approach.
