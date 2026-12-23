## 1. Phase 1 — Findings on the fixtures

- [x] 1.1 Extend `rpt inspect` to print each section's area and each line or box's end section and end y. Check this on every public fixture and on `example/d_donthuocb.rpt`.
- [x] 1.2 List, per object kind, whether its `ObjectPosition` record round-trips exactly. Find the `DrawingObject` end-y field and check that it round-trips. Record the result in design.md D3.
- [x] 1.3 Add a helper that computes a section's lowest allowed height and the page header/footer budget from rpt-model's page setup (design D1), with unit tests.

## 2. Phase 1 — Core commands

- [x] 2.1 `resize-section`: patch the Section record's `height` and refuse values outside the limits. Test on a public fixture, and grow `PageFooterSection1` in `example/d_donthuocb.rpt`.
- [x] 2.2 `shift-section`: patch every object's top (and the end y for lines and boxes). Refuse unknown kinds, lines or boxes that leave the section, and out-of-bounds shifts. Add tests, including a section with a line.
- [x] 2.3 `move-section`: splice the section run before or after a target in the same area, renumber `0x009d` codes, and remap `end_section_index` by section name. Refuse other areas and inverted lines or boxes. Test on `22_shared_variables` and on the group header sections of `example/d_donthuocb.rpt`.
- [x] 2.4 `verify` and the structure check: pair same-bytes runs under one area as **moved** (design D5), and add the expectations for the three commands. Add a test that an unrelated change still fails.
- [x] 2.5 Wire the three CLI subcommands with output safety and one-line results. Add CLI tests for each refusal message.

## 3. Phase 1 — Session and Save As

- [x] 3.1 Add the `ResizeSection`, `MoveSection` and `ShiftSection` commands to `EditSession`. Test that applying them and then undoing returns the opened bytes exactly.
- [x] 3.2 Let the Save As check accept moved sections and section records the session edited. Test a save after each command, and a failing save with an injected unrelated change.
- [x] 3.3 Extend `SaveSummary` with section height changes and moves (old and new label). Test it.
- [x] 3.4 Write sample outputs for the gate into `out/sections/` (gitignored):
  - a grown page footer;
  - a swapped pair of group header sections;
  - a shifted section with a line.

  Each comes from one public fixture and from `example/d_donthuocb.rpt`. Also write `out/sections/CHECKLIST.md` listing what to look at in Crystal Reports, including the 20 in details section from design.md Open Questions.
- [x] 3.5 Run `cargo test` and `cargo clippy --all-targets`.

## 4. [USER] Gate — confirm in Crystal Reports

- [x] 4.1 [USER] Open every file in `out/sections/` in Crystal Reports. Confirm that design view, preview and print show exactly the listed change and nothing else, and answer the section height cap question. Phase 2 starts only after this is ticked.

## 5. Phase 2 — Backend for the app

- [x] 5.1 `design_model`: add each section's stored name, area id, lowest allowed height and page budget. Add a flag for whether the part can be edited.
- [x] 5.2 Tauri commands `resize_section`, `move_section` and `shift_section`, returning `EditResult` like the other edits. Register them in `lib.rs`.
- [x] 5.3 Menu: Format › Section › Move Up / Move Down (Alt+↑ / Alt+↓), enabled from the menu state.

## 6. Phase 2 — Designer UI

- [x] 6.1 Section selection:
  - clicking a gutter label selects the section and highlights it;
  - Esc or selecting an object clears it;
  - the properties panel shows the label, stored name and an editable height, with limit messages that keep the typed text.
- [x] 6.2 Bottom-edge resize zone on every section row (at least 5 px, also on zero-height sections):
  - row-resize cursor;
  - live height shown during the drag, snapped and clamped;
  - one `resize_section` on release.
- [x] 6.3 Gutter label drag to reorder:
  - 3 px threshold;
  - drop line within the same area only;
  - not-allowed cursor elsewhere;
  - one `move_section` on release;
  - Alt+↑ / Alt+↓ and the menu items call the same command.
- [x] 6.4 Gutter context menu with Select All in Section. When the selection is exactly one section's objects, a vertical drag or ↑/↓ sends `shift_section`; ← and → keep moving only movable objects.
- [x] 6.5 Read-only parts: no resize zones, no label drag, section menu items disabled.
- [x] 6.6 After any section edit, re-render an open preview. The save summary lists section changes.
- [x] 6.7 EN and VI messages for every new label, menu item and refusal. Keep `messages.test.ts` passing.

## 7. Phase 2 — Checks

- [x] 7.1 Node tests for the pure helpers: drop position from row midpoints, clamped and snapped height, whole-section selection detection.
- [x] 7.2 Run `cargo test`, clippy, `npx vue-tsc -b` and `npm test`. Check the drag interactions in a browser with the fake backend (synthetic data).
- [x] 7.3 [USER] In the built app, grow Page Footer b in `example/d_donthuocb.rpt` until line (5) shows in Preview, swap two sections, shift one, Save As, and open the result in Crystal Reports.
