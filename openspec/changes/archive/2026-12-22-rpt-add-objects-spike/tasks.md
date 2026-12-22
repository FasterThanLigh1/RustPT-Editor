## 1. Vendored encoder

- [x] 1.1 Copy `rpt-reader` at `3f5beb5` into `vendor/rpt-reader`; replace its workspace dependencies with the same versions and `rpt-model` from git at the same rev; drop `[lints] workspace`
- [x] 1.2 Make `Rpt::reencode_contents` public (the only code change) and write `vendor/rpt-reader/PATCHES.md` with the diff, the reason and the upstream commit
- [x] 1.3 Add the `[patch."https://github.com/MrSrsen/rpt-rs"]` entry; check that `cargo tree` shows one `rpt-reader` and that `cargo test` passes for the CLI and the app unchanged
- [x] 1.4 Test: decode a public fixture, re-encode its unchanged logical bytes with `reencode_contents`, and check that `verify` reports zero record changes

## 2. Shared structure code

- [x] 2.1 `src/structure.rs`: find top-level object runs (`0x00a5`, `0x009f`, `0x00aa`, `0x00ac` to their `T + 1` close) by object name, and section runs (band to band close) by section name, with their area; unit tests on `02_product_catalog.rpt` and `22_shared_variables.rpt`
- [x] 2.2 Splice: insert a copied run before a section's band close, or after a section's run, or remove a run; re-encode the part through `reencode_contents` and return a `StreamReplacement`
- [x] 2.3 Naming: lowest free `Text<N>`, `<field><N>` and `Section<N>` per part; `--name` must be non-empty and unused
- [x] 2.4 Placement check shared with the editor's rules (section bounds, page width, minimum 15 twips)
- [x] 2.5 `Expectation::Structure` in `verify.rs` (D6): one added or removed top-level run of the expected length, content changes only in the record types D3 edits, length-only changes only in their enclosing records, other streams identical; unit test with an accepted and a rejected case
- [x] 2.6 Listing check (D6): expected object or section added or removed with the requested name, kind, geometry and text, everything else unchanged

## 3. Step 1: duplicate a text object

- [x] 3.1 `rpt duplicate`: copy the run into the same section, set name and position, add 1 to `object_count`; refuse field headings, other kinds and unknown names
- [x] 3.2 Tests on `02_product_catalog.rpt` Text3: output passes D6, `inspect` shows the copy, the copy has Text3's size and text; refusals write no file
- [x] 3.3 Stop here and report if 3.2 cannot pass

## 4. Step 2: add a text object

- [x] 4.1 `rpt add-text`: pick the template (D5), copy it into the target section, set name, position, size and text, add 1 to `object_count`; refuse line breaks, NUL and a missing template
- [x] 4.2 Tests: Vietnamese text into another section passes D6 and reads back exactly; no-template and out-of-bounds cases write no file
- [x] 4.3 Stop here and report if 4.2 cannot pass

## 5. Step 3: add a database field object

- [x] 5.1 `rpt add-field`: resolve `table.field` to the part's field definition index, copy the first pool-0 field object, set name, position, size, data source text and both index handles, add 1 to `object_count`; an unknown field lists the fields that can be placed
- [x] 5.2 Tests: add `product.sku` to Details and a field of another value type; output passes D6, `inspect` shows the binding, field definitions unchanged
- [x] 5.3 Stop here and report if 5.2 cannot pass

## 6. Step 4: delete an object

- [x] 6.1 `rpt delete`: remove the run, subtract 1 from `object_count`; refuse a field named by a field heading (naming the heading), subreport objects and other kinds
- [x] 6.2 Tests: delete a text object, a field heading (its link goes too), a field without a heading, and a box; each passes D6; refusals write no file
- [x] 6.3 Stop here and report if 6.2 cannot pass

## 7. Step 5: add a section

- [x] 7.1 `rpt add-section`: build the new run from the `--after` section without its objects, insert it after that section, set name, height and `object_count = 0`, add 1 to the area's `section_count`, add 1 to every `end_section_index` at or after the new layout index
- [x] 7.2 Tests: after Details in `02_product_catalog.rpt` and inside the two-section report header of `22_shared_variables.rpt`; output passes D6; every object keeps its section; every box ends in the same named section
- [x] 7.3 Stop here and report if 7.2 cannot pass

## 8. Gate material and checks

- [x] 8.1 `scripts/structure-gate.sh`: writes `01-duplicate.rpt` … `05-add-section.rpt` from `02_product_catalog.rpt` into `out/structure/` (gitignored) plus `CHECKLIST.md` listing what to look for in each, in order
- [x] 8.2 README section for the five commands; `cargo test`, `cargo clippy --all-targets` clean; remove `examples/probe_tree.rs`
- [x] 8.3 `openspec validate rpt-add-objects-spike --strict` passes

## 9. Final gate [USER]

- [x] 9.1 [USER] Open the five outputs in Crystal Reports in order, stopping at the first failure; record pass, fail or not tested per step, with what Crystal Reports showed
