## Why

The editor can move, resize and retext objects, but it cannot create or remove them, and neither can rpt-rs. Before anyone designs an add or delete feature in the app, we need proof that Crystal Reports accepts a file in which we inserted or removed whole objects and sections. This spike gets that proof on the command line, one step at a time, and stops at the first step that fails.

## What Changes

Five new `rpt` commands, built and tested in this order. If a step fails its own checks, the later steps are not built:

1. `rpt duplicate`: copy a plain text object into the same section, with a new name and position.
2. `rpt add-text`: add a text object to a section. Its formatting is copied from the first plain text object in the same report part; the name, text, position and size are new.
3. `rpt add-field`: add a database field object for a field the report already has a definition for. Its formatting is copied from an existing database field object in the same part.
4. `rpt delete`: remove a text, field, line or box object.
5. `rpt add-section`: add an empty section to an existing area, after a chosen section.

Every command does the following:
- writes to a new file and never to its input;
- refuses an output that already exists unless `--force` is passed;
- re-opens its output and checks it before keeping it;
- prints the name it gave the new object or section.

`rpt verify` already lists added and removed records and needs no change.

**Supporting change:** a patched copy of the pinned `rpt-reader` crate goes into `vendor/rpt-reader`, wired in with Cargo `[patch]`. The only change to it is making the existing method that re-encodes a whole new `Contents` stream public. Inserting or removing top-level records needs that method; the pinned crate keeps it private. This reverses the earlier "no vendoring" decision for this one crate only, as you chose.

## Capabilities

### New Capabilities
- `rpt-structure`: create and delete objects and sections in a .rpt file from the CLI, keeping names, counts and references consistent, and checking every output before it is written.

### Modified Capabilities
None. The existing edit commands and their "no record added or removed" rule are unchanged.

## Impact

- **Code:**
  - New module `src/structure.rs` (finding object and section record runs, splicing them, naming).
  - New subcommands in the CLI.
  - A new check, in `verify.rs`, that an add or delete changed only the expected records.
- **Dependencies:**
  - `vendor/rpt-reader`: the pinned crate with one visibility change. It keeps its MPL-2.0 headers and gets a `PATCHES.md` saying what changed and why.
  - The desktop app picks up the patched crate too, with no behaviour change.
- **Fixtures:** public fixtures only, mainly `02_product_catalog.rpt`. No real reports.
- **Not in scope:**
  - the desktop app;
  - subreports (the same code path should work, but it is not tested here);
  - pictures, subreports, charts, cross-tabs and other object kinds;
  - fields the report does not reference yet;
  - new groups.

## Assumptions to confirm

1. **Duplicate:** the copy goes into the same section at a `--left`/`--top` you give, drawn above the other objects. Duplicating a field heading is refused, because the copy would claim to be a second heading of the same field.
2. **Template for `add-text`:** the first text object in the part that is not a field heading and has exactly one paragraph with one literal run and no embedded fields. If there is none, the command refuses.
3. **Template for `add-field`:** the first database field object in the part. The field you name must already have a field definition in that part and be referenced there, because a definition stores only the column name and the table comes from the references. Blob fields are left out. Its display text (`table.field`) and field index are set on the copy.
4. **New object names** follow Crystal's own pattern: `Text<N>` for text, `<field><N>` for fields (e.g. `unit_price1`), with N being the lowest number not yet used in that part. `--name` overrides this and must be unused.
5. **Delete** removes text, field heading, field, line and box objects. It refuses:
   - a field object that a field heading points to;
   - a subreport object;
   - any other kind.
6. **New sections** are named `Section<N>`, with the lowest free N in the part. They are empty, use the height you give, and copy their format flags from the section they follow.
7. **Placement checks** match the editor: inside the page width and section height, and at least 15 twips wide and high.
8. **The [USER] gate:** you open the five outputs in Crystal Reports in step order and stop at the first that fails. Steps after a failure count as not tested.
