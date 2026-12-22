## 1. Setup and probes (answer R2, R3 and the image format before building on them)

- [x] 1.1 Create the Cargo package at the repo root. It has lib + bin `rpt`, `rpt-reader` as a git dependency pinned to `rev = 3f5beb51dd34d36c4a4326280d25f473b44889d1`, plus `clap` (derive) and `anyhow`. Commit `Cargo.lock`, and add a `.gitignore` covering `target/` and `tests/fixtures/public/`. Done when `cargo build` passes.
- [x] 1.2 Probe the `rpt-reader` public API. It must decode and encode the `Contents` stream at any path (root and `Subdocument N`), serialize the tree, patch fields with resize, and call `anonymize`'s metadata step. Write the findings into design.md D1. Result: subreports aren't reachable through the public API, so the PO chose the one-stream wrapper over vendoring (D1).
- [x] 1.3 Write `scripts/fetch-fixtures.sh`, which downloads a fixed list of rpt-rs fixtures at the pinned commit. The list needs at least one report with subreports, text objects, formulas and a `zlibBLOB`. Pick the list by inspecting the public corpus only.
- [x] 1.4 Probe a public fixture to find the text and formula string encoding and the `zlibBLOB` payload layout (framing, image format). Record the answers in design.md (Context and D6).
- [x] 1.5 [USER] Build synthetic reports in the Crystal Reports designer using fake Vietnamese text. Include one subreport, a text object, a formula and a cached picture. Save the oracle pairs `base.moved`, `base.resized`, `base.text-long`, `base.text-short`, `base.formula-long` (D9) into `tests/fixtures/synthetic/`. Tasks 2–3 can start with the public fixtures, but 5.4 needs these files.
  - 2026-12-22: superseded by the real-report gate (`d_donthuocb.rpt`, PO decision). The cached-image format and whether resize must update `bounds` move to a follow-up change.

## 2. rpt-read

- [x] 2.1 `read`: open a file from memory and list every report (`main`, then each `Subdocument N` with its name), each section with its kind and height, and each object with its name, kind, left, top, width, height and font. Also count text objects, text runs, formulas, cached images, `Embedding N` and `SavedRecordsStream N` streams.
- [x] 2.2 Show text-run and formula bodies only when `--show-text` is passed. Output must be UTF-8 so Vietnamese prints correctly.
- [x] 2.3 Errors: one-line messages naming the file, plus the stream when relevant, for missing, empty, non-CFB and truncated files, a missing `Contents`, and a corrupt stream. Add the `catch_unwind` backstop with a quiet panic hook. Exit codes: 0, 1, 2 (D7).
- [x] 2.4 `rpt inspect` CLI command, with a test that default output contains no text-run content from the fixture.

## 3. Save path and verify

- [x] 3.1 `save`: read the input into memory, refuse an existing output without `--force`, and refuse output == input even with `--force`. Copy to a temp file next to the output, overwrite only the changed streams with `cfb`, re-check, then rename (D3).
- [x] 3.2 Re-encode a `Contents` stream at any path, keeping the original header record and IV (D3 step 2).
- [x] 3.3 `verify`: compare streams (path set, raw bytes, "re-encoded, records identical"), diff records with LCS alignment, classify each change as length-only or content-changed, and print record paths. Text appears only with `--show-text`. Exit 0, 1 or 2.
- [x] 3.4 Build the expected-change assertion used by every edit and by batch: one content change at the target, and length-only changes on its ancestors only (D5).
- [x] 3.5 `rpt roundtrip`: re-encode every `Contents` stream. Test that verify shows zero record changes and no non-`Contents` stream change, on every public fixture.
- [x] 3.6 Tests: the input's bytes and mtime are unchanged after success and after failure; an existing output is refused and `--force` overwrites it; a failure leaves no partial output or temp file.

## 4. Edits

- [x] 4.1 Selector resolution (`--report`, `--object`, `--run`, `--formula`) shared with `inspect`. A selector that matches nothing lists the valid choices and writes no file.
- [x] 4.2 `rpt move`: patch `0x00be` left and top. Include a case that crosses the 2-byte to 4-byte narrowing-twips boundary.
- [x] 4.3 `rpt resize`: patch `0x009e` width and height (and `TwipRect` if the oracle shows Crystal Reports changes it, R5).
- [x] 4.4 `rpt set-text`: replace run *n*, longer and shorter, with Vietnamese text. A character the encoding can't store is refused with an error naming it.
- [x] 4.5 `rpt set-formula`: replace the body, longer and shorter. Test that growing then restoring the original gives zero record changes against the input.
- [x] 4.6 Run every edit on `main` and on a subreport. Assert that only the target `Contents` stream changes and the expected-change assertion holds.

## 5. Scrub

- [x] 5.1 Leave every `zlibBLOB` stream byte-identical and count it for the warning. Blanking was dropped by PO decision after the task 1.4 probe (design.md D6).
- [x] 5.2 Clear Author and Last-Saved-By, and cut re-import paths down to the file name (D6).
- [x] 5.3 Always print the manual-check warning to stderr, with the `zlibBLOB N`, `Embedding N` and `SavedRecordsStream N` counts.
- [x] 5.4 `rpt scrub` CLI command. Test that verify shows changes only in `SummaryInformation` and re-import path records, and that `zlibBLOB` streams are byte-identical.

## 6. Bad-input robustness

- [x] 6.1 Test: truncate a fixture at 200 offsets and flip bytes inside each `Contents` stream. Run inspect, roundtrip and verify on each copy, and assert a clean error and no panic.
- [x] 6.2 Test: an empty file, a text file named `.rpt`, a CFB file with no `Contents`, and a missing path each give the expected one-line error.

## 7. Batch and reports

- [x] 7.1 `rpt batch`: discover files recursively, write outputs under `<out-dir>` mirroring each file's relative path, and run the D8 operations on `main` and the first subreport. Each operation is checked by the expected-change assertion. One file failing doesn't stop the batch, and an existing output needs `--force`.
- [x] 7.2 `SAVE_REPORT.md`: counts plus one row per (file, report, operation) with PASS, FAIL or SKIP and a reason. Reasons come from a fixed set of messages, stream paths and record types, with no record text.
- [x] 7.3 `CHECKLIST.md`: a version header, then one row per output with the expected change in words, the D8 columns and the step list, including the Hsoft UAT runtime check on the unmodified output.
- [x] 7.4 Test: batch over a folder of fixtures plus a truncated .rpt and a .txt file. Check the exit code, the FAIL row, that the .txt is ignored, and that both reports are grepped and contain none of the fixtures' text runs or formula bodies.

## 8. Wrap-up

- [x] 8.1 Write a README covering build, each command with an example, the privacy rules (real reports stay local, `--show-text` is opt-in), the binary-name clash with rpt-rs's `rpt`, and the MPL-2.0 notice for the dependency.
- [x] 8.2 Run `cargo test` and `cargo clippy`, and run batch on all public and synthetic fixtures. Paste the summary counts from SAVE_REPORT.md into the change.
  - 2026-12-22, public fixtures: `cargo test` 14 passed, 0 failed. `cargo clippy --all-targets` reports no warnings. Batch: 4 files, 48 operations, 44 PASS, 0 FAIL, 4 SKIP (the SKIPs are `22_shared_variables` main and subreport, which have no text objects).
  - 2026-12-22, one real report (`d_donthuocb.rpt`, run locally; only text-free results read): 15 operations, 14 PASS, 0 FAIL, 1 SKIP (subreport text run too short to shorten). The PO accepted this in place of a synthetic-fixture run.
- [x] 8.3 [USER] (2026-12-22: PO confirmed the gate is OK.) Final gate: run `rpt batch` on your real reports on your own machine. Open each output in the Crystal Reports designer (2016–2025) on Windows and in the Hsoft UAT runtime, and record pass or fail per file and operation in CHECKLIST.md. Pick the next step from design.md's Migration Plan table, using D10 if roundtrip fails.
