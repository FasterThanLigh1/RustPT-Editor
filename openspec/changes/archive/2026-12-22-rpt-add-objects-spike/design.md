## Context

See proposal.md for why. The facts below come from rpt-rs `docs/format/04`, `06` at the pinned commit `3f5beb5`, and from dumping the record tree of the public fixtures `02_product_catalog.rpt` and `22_shared_variables.rpt`.

- **Layout is a flat run of top-level records, not a tree.** An area, its sections and their objects are siblings at the top level of `Contents`, in order:

  ```text
  0x008a Area (section_count)                      ← area opens
    0x009c, 0x00ff                                 ← area codes and format
    0x0095 DetailBand  { 0x008c Section (height, object_count, name) }   ← section opens
    0x009d, 0x00ff                                 ← section codes and format
    0x00a5 TextObjectContainer { 0x009e ObjectName (width, height, name) }
      0x00be ObjectPosition, 0x00fd, 0x00ed, 0x00c0, 0x00c2, 0x0101, 0x0008, … 0x0166?
    0x00a6                                         ← text object closes
    0x009f FieldObject { 0x009e ObjectName } … 0x00a0   ← field object
    0x00aa { 0x00a9 DrawingObject { 0x009e } } … 0x00ab ← line
    0x00ac { 0x00a9 DrawingObject { 0x009e } } … 0x00ad ← box
    0x0096                                         ← section closes
  0x008b                                           ← area closes
  ```

  The format's rule: a record of type `T` is closed by an empty record of type `T + 1`. Bands use the odd codes `0x8d`–`0x99` (report header … group footer).
- **No absolute offsets, and top-level masks are local.** A top-level record's content is XOR-masked with its own type only. So a run of top-level records copied byte for byte reads the same wherever it is put at the top level. Nothing else in the stream needs fixing when a run is inserted or removed.
- **What the pinned rpt-rs can't do:**
  - Its public write methods change bytes *inside* one existing record: `patch_record_field`, which recomputes the length prefixes of that record and every record enclosing it, and `patch_record_bytes[_resize]`.
  - Inserting or removing a top-level run needs the whole new logical stream deflated and encrypted again. That is `Rpt::reencode_contents` → `codec::encode_contents`, and both are private.
  - The cipher is a modified AES-128 with an engine-specific key schedule (`codec/crypto.rs`), so re-implementing it means copying rpt-rs code anyway.
- **Field edits are safe where the field table round-trips.** `patch_record_field` refuses a record whose table does not re-emit it byte for byte. Every record this spike edits read `exact=true` on the fixtures: ObjectName, ObjectPosition, Section, Area, TextObject, FieldObject and DrawingObject.
- Our existing pieces:
  - `RptFile` decodes every part through a one-stream wrapper (rpt-save-spike D1).
  - `edit::patch_records` applies field edits and re-reads between writes.
  - `save::write_output` handles output safety.
  - `verify::compare` aligns records by longest common subsequence, so an inserted run shows up as *added* records rather than as every later record changing.

## Goals / Non-Goals

**Goals:**
- Splice whole object and section runs in and out, with every count, name and reference left consistent.
- Keep the vendored diff to one line, so it is easy to drop once upstream exposes the method.
- Reuse the existing field edit, output safety and verify code.

**Non-Goals:**
- Building records from nothing. Every new run is a copy of an existing run in the same part, so its schema versions match the file.
- Touching field definitions, the query session or any stream other than the edited part's `Contents`.

## Decisions

### D1. A vendored `rpt-reader` with one method made public
- **What:**
  - `vendor/rpt-reader/` is a copy of the crate at the pinned commit.
  - Its `Cargo.toml` turns the rpt-rs workspace dependencies into the same versions, plus `rpt-model` from git at the same rev.
  - The one code change: `fn reencode_contents` becomes `pub fn reencode_contents`.
  - The root `Cargo.toml` gets `[patch."https://github.com/MrSrsen/rpt-rs"] rpt-reader = { path = "vendor/rpt-reader" }`, so rpt-render and the other rpt-rs crates use the same patched copy.
  - `vendor/rpt-reader/PATCHES.md` records the change, the reason and the upstream commit.
  - Files keep their MPL-2.0 headers.
- **Why:** this was your choice. The method already exists, is tested upstream, and takes the original raw stream (header plus IV) together with new logical bytes. Making it public is the smallest change that unlocks inserting and removing records.
- **Alternatives:**
  - Our own encoder: it means copying the cipher code, which is more vendored MPL code, not less.
  - A public fork: needs a repository you own.
  - Waiting for upstream: blocks the spike.

### D2. Finding runs
- **Object run:** from its opening record to the matching closing record (`T + 1`) at the top level. The object is identified by the name in its nested `0x009e`. The opening types handled are `0x00a5` (text and field heading), `0x009f` (field), `0x00aa` (line) and `0x00ac` (box). Any other kind is refused, which is what the delete rules need.
- **Section run:** from its band record (an odd code `0x8d`–`0x99`, nesting the `0x008c` Section) to the band's closing record. The section's objects lie between its `0x00ff` format record and that close.
- **Area:** the nearest `0x008a` before the section.
- Runs are found by walking the top-level records of the part's record tree each time. Nothing is cached across writes.

### D3. Splice, re-encode, then edit fields
Each command runs in three phases on one part, re-reading the part between phases:

1. **Splice.**
   - Copy the part's logical bytes.
   - Insert the template run's bytes, or remove the target run's bytes:
     - new objects go just before the target section's band close, so they draw on top;
     - new sections go just after the `--after` section's band close.
   - Encode with `reencode_contents` (D1), and take the part's `Contents` stream from the wrapped result as the rpt-save-spike edit path does.
2. **Edit fields** with `patch_records`:
   - the new object's or section's name, position, size, text or data source;
   - the section's `object_count` or the area's `section_count`;
   - any `end_section_index` values and section codes (D4).
   - These all go through the field table, so string lengths and nested length prefixes are recomputed upstream.
   - The one exception is FieldObject `data_source`. It is a field reference (text, pool, index), which `patch_record_field` cannot write. Its bytes are replaced with `patch_record_bytes_resize`, at the region the field table reports, in the string form the template already uses, then read back through the field table.
3. **Check:** see D6.

A new section is built from the `--after` section's run with its objects cut out: band record, `0x009d`, `0x00ff`, band close. Then the name, the height and `object_count = 0` are set.

### D4. How record IDs, names and references stay consistent
This is the core of the spike. Every way the file ties one record to another is listed here, with what each operation does about it.

**Record IDs: there are none.**
- On the fixtures, object and section records carry no numeric identity. The only candidates are:
  - ObjectName's two trailing words, `-1` on every object;
  - the empty `0x0165` ObjectMarker and `0x0151` XmlDefinition;
  - the empty repository URI.
- A copied run carries these over unchanged. If Crystal Reports turns out to need them unique, the gate shows it at step 1.
- Our own record addresses (type plus pre-order index, as used by `patch_records` and `verify`) are *positional*. A splice shifts every later index of the same type, so addresses are always recomputed from a fresh read after a splice, never carried across one.

**Names**, unique within a part:

| Name | Where | Referenced by | Rule |
|---|---|---|---|
| Object name | `0x009e.name` | `0x0166` FieldHeadingLink (a heading names its field object) | New names: `Text<N>` or `<field><N>` with the lowest free N in the part, or `--name` if it is unused. A duplicate of a field heading is refused, so no second link to one field appears. Deleting a field that a heading names is refused, so no link dangles. Deleting a heading removes its link with it, since the link is inside the heading's run. |
| Section name | `0x008c.name` | nothing found | `Section<N>`, lowest free N in the part, or an unused `--name`. |

**Counts**, which the engine sizes its arrays from:

| Count | Record | Kept consistent by |
|---|---|---|
| Objects in a section | `0x008c.object_count` (u16) | +1 on add or duplicate, −1 on delete |
| Sections in an area | `0x008a.section_count` (u16) | +1 on add-section |
| Paragraphs and runs in a text object | `0x00a5.paragraph_count`, `0x00c0.run_count` | Unchanged: the `add-text` template must have one paragraph with one literal run, and only its text is replaced |
| Field pools | `0x006e` FieldManagerEntry | Unchanged: no field definition is added |

**Index references:**

| Reference | Points at | Kept consistent by |
|---|---|---|
| FieldObject `data_source` `(text, pool, index)` and the trailing `field_index`, `field_kind` handle | The part's database field definitions (`0x0073`, pool 0) in storage order | `add-field` sets the display text `table.field`, pool 0, and the definition's index in both places. Definitions are never added, removed or reordered, so existing indexes stay valid. A definition stores only the column name, not its table, so `table.field` is resolved from the database field references the part already holds (field objects, group conditions and the like). Each reference must match the column name of the definition at its index, and conflicting references are refused. Blob columns are left out, since Crystal Reports places them as picture objects. |
| DrawingObject `end_section_index` | The section a line or box ends in, by **layout** index (report header, page header, group headers, details, … page footer), not by storage order | `add-section` adds 1 to every `end_section_index` at or after the new section's layout index. Confirmed on `02_product_catalog.rpt`: Line1 in the report header has 0, Box1 in Details has 5, Line3 in the page footer has 10, while the page header is stored first. The layout index is taken from the section order rpt-model reports, matched by section name. |
| Section code `0x009d` (u16, no field table) | The section's index within its area: 0, 1, 2, … in storage order. Found while building step 5: the two report header sections of `22_shared_variables`'s subreport hold `0000` and `0001`. | `add-section` gives the new section the index after `--after` and adds 1 to every later section in that area. These two bytes are written directly and read back, because rpt-rs has no field table for the record. An area whose codes are not 0, 1, 2, … is refused. |
| Subreport object | `Subdocument N` | Never deleted (refused) |

**Not references:** formulas cannot name objects. A section's conditional formulas live in that section's own `0x00ff` records, so a new section gets a copy of them, the same as its other format flags. No other stream is known to name objects or sections, and every other stream is left byte-identical.

### D5. Templates
These follow your answers:
- **`add-text`:** the first text object, in storage order, that:
  - is not a field heading;
  - has `paragraph_count = 1`;
  - holds exactly one `0x00c2` run and no `0x00c4` embedded field.
- **`add-field`:** the first `0x009f` whose data source is in pool 0.

The template's whole run is copied, so the new object also inherits the template's conditional formatting, tooltip and hyperlink. `inspect` will show this, and the gate covers it.

### D6. Checking each output
Before writing, the command re-opens the output and checks two things:

- **Listing check** (`PartListing` before and after):
  - exactly the expected object or section was added or removed, with the requested name, kind, geometry and text;
  - every other object and section is unchanged in section, geometry and text.
- **Record check** (`verify::compare`):
  - only the edited part's stream changed, and every other stream is identical;
  - the added (or removed) records form one top-level run, the size of the template (or target) run;
  - nothing else was added or removed;
  - every *content* change is in one of the records D3 edits: ObjectName, ObjectPosition, TextObject, FieldObject, Section, Area or DrawingObject;
  - every *length-only* change encloses one of those.

This is a new `Expectation::Structure` beside the existing ones. The section code `0x009d` is also allowed to change (D4).

`verify` aligns sibling records in two passes: byte-identical records first, then records of the same type in the gaps between them. Matching by type alone paired the wrong neighbours when one of several identical-looking runs was removed (deleting one of six field headings made the other headings' links look edited). Even with two passes, the record check counts the added and removed records instead of naming which copy is new. The listing check pins that down, and it also compares each line's and box's end section by name.

### D7. CLI
- Five subcommands, parsed and wired like the existing edit commands.
- `--report` takes the same part selector.
- `--section` and `--after` take a section name exactly as `inspect` prints it (e.g. `DetailSection1`, `Section2`).
- On success each command prints one line, e.g. `added Text16 to Section1`.
- Errors list the valid choices, as the edit commands do.

### D8. Order and the stop rule
- The steps are built in the proposal's order. A step is "done" when its tests pass and its output passes D6.
- If a step cannot be made to pass, the spike stops and reports, and the later steps are not built.
- For the gate, one script writes the five outputs from `02_product_catalog.rpt`, each building on the original, plus a checklist of what to look for in Crystal Reports.

## Risks / Trade-offs

- **Crystal Reports keeps per-object state we have not seen** (a hidden ID, a count in the report root, a cache in another stream). → The gate is the test. Step 1 (duplicate) exposes it first and stops the spike, before more is built on a wrong model.
- **A copied template brings along conditional formulas, tooltips or hyperlinks.** → Accepted for a spike. `inspect` shows them. A later change can reset them.
- **The value type differs from the template's** (adding a number field with a string field's formatting). → Every field object stores all type format wrappers (`0x00f1`, `0x00f9`, `0x00ef`, `0x00f3`, `0x00f7`, `0x00f5`, `0x00fb`), and the engine picks one by type. If Crystal Reports objects, the gate shows it at step 3.
- **Layout index mapping is wrong for some report shape** (multi-section groups, hidden sections). → Unit test on a multi-section area (`22_shared_variables` has a two-section report header). The add-section check confirms that every box still ends in the same named section.
- **The vendored crate drifts from the pin.** → `PATCHES.md` records the one-line diff and the upstream commit. Dropping the `[patch]` line restores upstream.
- **Positional record addresses go stale after a splice.** → They are never reused across a splice (D4), and every edit re-reads the part.

## Migration Plan

- Nothing to migrate. The `[patch]` affects the CLI and the desktop app alike, with no behaviour change, since the method was only made public.
- **Rollback:** delete `vendor/rpt-reader` and the `[patch]` section, then drop the five subcommands.
