## Context

proposal.md (Why) explains the motivation. The project has no code yet. A .rpt file is laid out as follows; these facts come from rpt-rs `docs/format/02`–`06` at commit `3f5beb5`:

- **Container:** a CFB/OLE2 file. Its streams include `Contents`, `QESession`, `PromptManager`, `ReportInfo`, `SummaryInformation`, `zlibBLOB N`, `BLOB N`, `Embedding N` and `SavedRecordsStream N`. Each subreport is a `Subdocument N` storage with its own `Contents` stream.
- **`Contents` stream:**
  - It starts with a plaintext header record (`0xFFFF`) holding a 16-byte IV.
  - The payload is AES-128-CFB, using an engine constant as the key, followed by a single zlib deflate stream.
  - After that come TSLV records. Each record has a per-record XOR mask. Records nest as length-prefixed containers.
  - The tree holds no absolute offsets. Changing a record's length means changing its own length prefix and the length prefix of every record that encloses it, and nothing else.
- **Record types:**
  - Positions are in `0x00be` ObjectPosition. These are narrowing twips: 2 bytes below `0x8000`, 4 bytes above, so a move can change the record's length.
  - Sizes are in `0x009e` ObjectName.
  - Text runs are in `0x00c2` TextObject, stored as an lp-string.
  - Formulas are in `0x0076`.
  - Cached pictures are referenced from `0x00b1`/`0x00ae`. Their bytes are in `zlibBLOB N`.
- **Text encoding** (probed in task 1.4): records flagged "enhanced" store strings as UTF-8 with a big-endian u32 byte count that includes the NUL, and rpt-rs encodes edits the same way. Non-ASCII text in `02_product_catalog.rpt` decodes correctly. Vietnamese text still needs confirming on your synthetic fixtures.
- **Where rpt-rs falls short:** its write path (`reencode`, `patch_record_field`, `patch_record_bytes[_resize]`, `anonymize`) has only been checked by re-reading output with rpt-rs itself. Nothing says Crystal Reports opens patched files. The docs do not say whether it can write `Subdocument N/Contents`.

Constraints:
- The user's real reports may contain patient data (see proposal, assumption 4).
- The tool runs on macOS and Windows.
- The final gate targets the Crystal Reports designer (2016–2025) and the Crystal Reports runtime for Visual Studio.

## Goals / Non-Goals

**Goals:**
- Reach the Crystal Reports gate with as little new code as possible. The spike exists to learn whether Crystal Reports accepts our files.
- Make every claim in the specs checkable by our own `verify`, so a failure at the gate points to one cause.
- Keep report content out of the agent's context, the repo, and every generated report.

**Non-Goals:**
- A stable library API, or an editing model a UI could use later.
- Matching the exact raw bytes Crystal Reports itself produces. Deflate output varies between encoders, so only decoded records are compared.
- Scrubbing static text, formulas, saved data, or `DocumentSummaryInformation`. Scrub only warns about these.
- Support for Crystal Reports 8.5, XI or 2008.

## Decisions

### D1. Library: depend on rpt-rs (`rpt-reader`) at a pinned commit, i.e. option (a)

| | (a) Git dependency, pinned `rev` | (b) Vendor only the reader and codec | (c) Our own reader and writer |
|---|---|---|---|
| Time to first Crystal Reports test | Days | Days to a week, untangling `rpt-reader`'s internal modules | Weeks: re-derive the AES variant (transposed state, non-standard key schedule, fixed key), the masks, TSLV and field tables |
| Code we own | Only the edits, verify, scrub, batch and CLI | Plus the vendored reader and codec. `rpt-reader` is large: `codec/`, `records/` and `tree/` | Everything |
| Proven reading | rpt-rs: "lossless on every file in the test corpus" (154 files) | Same code, but frozen | None until we build a corpus |
| Write-path control (subreports, resize) | Limited to the public API. Writing subreports is unverified (R2) | Full: we patch the code freely | Full |
| License | MPL-2.0 as a dependency. No obligations unless we change and ship its files | MPL-2.0 per file. Vendored files keep their notices, and changes to them must be published as source when we ship | Ours |
| Upstream risk | API marked unstable, not on crates.io, small project. Pinning `rev` plus `Cargo.lock` freezes it | No upstream fixes reach us | None |
| Build footprint | `rpt-reader` and its dependencies (`cfb`, `miniz_oxide`, `thiserror`, …). We don't link the render or database crates | Similar | Similar (`cfb`, `miniz_oxide`) |

**Recommendation: (a).** The spike asks whether Crystal Reports accepts our output, and (a) gets us to that test fastest, on a reader already tested on 154 files. `patch_record_bytes_resize` already updates the length fields of enclosing records, which is the hardest part of the "grow or shrink" requirement. Option (c) puts weeks of reverse-engineering in front of the one question that matters, and still relies on the same publicly documented key.

**API probe (task 1.2, done):**
- **Root `Contents`:** the public API covers everything we need.
  - `Rpt::reencode` handles roundtrip.
  - `Rpt::patch_record_field` handles all four edits through field tables: `0x00be` `left`/`top`, `0x009e` `width`/`height` (plus `bounds`), `0x00c2` `text`, and `0x0076` `text` (plus `syntax`: 0 = Crystal, 1 = Basic). Under `EditPolicy::Checked` it also proves that the record round-trips through its table, and that the written record reads back with only that field changed.
  - `Rpt::anonymize` blanks `SummaryInformation` Author and Last-Saved-By, and cuts `0x0142` re-import paths to the file name, in the main report **and** every subreport. All of its edits keep the original length.
- **`Subdocument N/Contents`:** no public decode or encode. Inside rpt-rs these streams keep only their raw bytes, and `encode_contents`, `resize_joined_region` and `rewrite_stream` are `pub(crate)`.
- **Strings:** "enhanced" records store strings as UTF-8 with a big-endian u32 byte count that includes the trailing NUL. "Simple" records store NUL-terminated bytes.

**Subreport edits: a one-stream wrapper (chosen by the PO instead of vendoring):**
1. Copy the subreport's raw `Contents` bytes into an in-memory CFB as its only, root `Contents` stream.
2. Open that with `Rpt::read`.
3. Call the same public `reencode` or `patch_record_field` used for the main report.
4. Take the new `Contents` stream out of the returned bytes.
5. Splice it into the real file at `Subdocument N/Contents` (D3).

The main report and subreports share one encode path, there's no vendored code, and no MPL-licensed files sit in our repo. Cost: rpt-rs builds a throwaway model for each wrapped stream, which is cheap at report size.

Dependency line: `rpt-reader = { git = "https://github.com/MrSrsen/rpt-rs", rev = "3f5beb51dd34d36c4a4326280d25f473b44889d1" }`.

Name clash: rpt-rs also ships a binary named `rpt`. We depend only on the library crate, so nothing clashes at build time. Installing both CLIs with `cargo install` would collide, which is noted in the README.

### D2. One package, a few modules

The repo root holds one Cargo package with `src/main.rs` (the CLI) and `src/lib.rs`, plus these modules:
- `read`: open the file and list reports, sections and objects
- `save`: replace streams and write the output safely
- `edit`: find a target, then move, resize, set-text or set-formula
- `verify`: the decoded diff
- `scrub`
- `batch`

The CLI uses `clap` (derive), because hand-parsing nine subcommands with their flags would cost more than the dependency. Errors use `anyhow`, with context that names the file and stream. We add no other crates unless a probe shows we need one (see D6 for images).

### D3. Save pipeline: copy the container, then replace only the changed streams

1. Read the input with `fs::read` into memory. The input is never opened for writing.
2. Decode the target `Contents` stream, apply the edit to its record tree, then re-serialize, deflate and encrypt with **the stream's original header IV**. Keep the header record byte-for-byte.
3. Copy the input bytes into a temp file next to the output. Open the temp file with `cfb` read-write, overwrite only the changed streams, and flush.
4. Re-open the temp file. Run the `verify` classification (D5) against the input. If the result is not what the operation expects, delete the temp file and fail.
5. Rename the temp file to the output path.

The no-clobber check runs before step 3. An output path that canonicalizes to the input path is refused, even with `--force`.

*Why copy and modify rather than build a new CFB:* copying keeps every untouched stream's bytes, plus directory entry order, CLSIDs, state bits and storage timestamps. Crystal Reports may check any of these. Building a fresh container would change all of them, and a rejection at the gate would then have many possible causes.

*Roundtrip* runs steps 2–5 for every `Contents` stream with no edit. This makes the gate exercise our encoder and not a plain byte copy.

### D4. Targeting and edits

Selectors resolve in this order: report (`main`, subreport name, or `Subdocument N`), then object (by the name in `0x009e`), then record. They come from the same listing that `inspect` prints, so the two never disagree. A selector that matches nothing fails and lists the valid choices.

| Command | Record | Method |
|---|---|---|
| move | `0x00be` ObjectPosition, `left` and `top` | Field patch. The width of narrowing twips may change, so the resize-capable path is used |
| resize | `0x009e` ObjectName, `width` and `height` (plus its `TwipRect` if needed, see R5) | Field patch |
| set-text | `0x00c2` TextObject run *n*, lp-string | Replace bytes with resize. The lp-string's own count is recomputed |
| set-formula | `0x0076` body text | Replace bytes with resize |

Every edit goes through `Rpt::patch_record_field` with `EditPolicy::Checked`. For a subreport, it runs on the one-stream wrapper described in D1.

### D5. Verify: diff the decoded records, not the raw bytes

- **Streams:** compare stream path sets and raw bytes. A `Contents` stream whose bytes differ is decoded on both sides.
- **Records:** walk the two record trees in parallel. Where a node's child type sequences differ, align them with a small LCS and report added or removed children.
- **Classification:** a matched record counts as *length-only* when its field bytes, with child records excluded, are equal and only its length prefix differs. Otherwise it is *content-changed*.
- **Record path:** shown as `main › Section 3 › Text1 › 0x00be ObjectPosition`.

Each edit operation knows what it expects: one content change, at the target path, and length-only changes only on that record's ancestors. D3 step 4 and `batch` assert exactly that. This one function implements both the "only the intended record changes" requirement and the `verify` command.

### D6. Scrub

- **Images: reported, not blanked (PO decision after task 1.4).**
  - The only public `zlibBLOB` (`02_product_catalog.rpt`, `zlibBLOB 273l`, 519 bytes) is **not** zlib or raw deflate at any offset from 0 to 23. Its bytes look random, so it is probably encrypted.
  - rpt-rs lists `zlibBLOB` as "recognized but not decoded", and its cipher functions are private.
  - Scrub therefore leaves every `zlibBLOB` stream byte-identical and lists the count in its warning.
  - Blanking can come in a later change, once the synthetic fixtures (task 1.5) show the format. Options then: decode it with the cipher, if it can be identified, or have the user re-save without cached images.
- **Metadata:** `Rpt::anonymize` covers the main report and every subreport (D1 probe). Its output bytes are the scrubbed file.
- **Warning:** printed to stderr every time. It includes counts of `zlibBLOB N`, `Embedding N` and `SavedRecordsStream N` streams.
- **Expected change:** no stream changes except `SummaryInformation` and the `Contents` streams holding re-import paths. Inside those `Contents` streams, every changed record must be a re-import record (`0x0142`) or one that encloses it and differs only in length.

### D7. No panics on bad input

All of our parsing returns `Result`. The upstream reader might still panic on malformed bytes. As a backstop, each per-file operation runs inside `catch_unwind`, with a quiet panic hook. A caught panic becomes `error: <file>: internal decoder error (please report)` with exit code 2.

A test truncates a fixture at 200 offsets and flips bytes in each `Contents` stream, and asserts that no panic escapes. Exit codes: 0 means OK or no differences, 1 means a difference or a batch failure, 2 means a usage or read error.

### D8. Batch, and the two reports

- **Discovery:** find files recursively by the `.rpt` extension, case-insensitive. Outputs go to `<out-dir>/<rel-dir>/<stem>.<op>.<report>.rpt`.
- **Operations** for each report (main, plus the first subreport if there is one):
  - **move:** +144 twips (0.1 in) to left and top on the first object
  - **resize:** +144 twips to width and height on the first object
  - **set-text:** on the first text run, first longer (original + " – Kiểm tra lưu tiếng Việt"), then shorter (the first half of the original's characters)
  - **set-formula:** on the first formula, first longer (body + a comment line in that formula's syntax: `// rpt kiểm tra` or `' rpt kiểm tra`), then the shrink, which restores the original. The shrink is checked against the input with `verify` and must show zero record changes.
  - **scrub**
- **`SAVE_REPORT.md`:** counts, then one row per (file, report, operation) with PASS, FAIL or SKIP and a reason. Reasons are drawn from a fixed set of messages plus stream paths and record types. **They never include record text.** Every error type that could carry a field value is redacted before it reaches the report.
- **`CHECKLIST.md`:**
  - A header asking for the Crystal Reports designer version and the runtime version.
  - Then, for each output file: what changed, in words ("main › Text1 moved 0.1 in right and down"; "subreport *Sub1* formula @Total has a new comment line"). Object and formula names appear, but text does not.
  - Columns: *Designer opens*, *Change visible*, *Formula Check OK* (formula rows only), *Runtime VS opens/prints*, *Notes*.
  - Steps: open in the designer with no dialog; look at the Design tab; for formulas, open the Formula Workshop and click Check; preview without refreshing data; then load the **same output file, not a designer re-save**, in the Hsoft UAT runtime. A designer re-save would hide runtime problems.

### D9. Fixtures and privacy

- **Public fixtures:** `scripts/fetch-fixtures.sh` downloads a fixed list of rpt-rs fixtures at the pinned commit into `tests/fixtures/public/`, which is gitignored. Task 1.3 picks a handful that include subreports, text, formulas and cached images. If fixtures are missing, tests fail with "run scripts/fetch-fixtures.sh". They are never skipped silently.
- **Synthetic fixtures (user):** saved in `tests/fixtures/synthetic/` and committed. Each one comes with an **oracle pair**, where the user makes the same edit in the Crystal Reports designer and saves a copy: `base.rpt`, `base.moved.rpt`, `base.resized.rpt`, `base.text-long.rpt`, `base.formula-long.rpt`. Running our `verify` on each pair shows which records and header bytes Crystal Reports itself changes. Our edits must change the same records. This answers R3 and R5 cheaply.
- **Real reports:** the agent never reads, inspects or runs batch on them. The user runs batch locally.

### D10. Fallback: SAP's Java SDK if Crystal Reports rejects our files

**When to use it:** `roundtrip` output fails in the designer or the runtime, and fixing D3 (header, IV, deflate level, container layout, guided by the oracle pairs) doesn't help within a time box of about 2 days.

**What it is:** SAP Crystal Reports for Eclipse (CR4E) and its runtime, the Java Reporting Component (JRC). The JRC exposes `ReportClientDocument`, the in-process RAS SDK. In principle it can open a .rpt, change objects through the report-definition and object controllers, change formula text, and `saveAs` a new file.

**What we have confirmed:**

| Claim | Status |
|---|---|
| Free for developers. SAP's FAQ: "free add-ons for developers using .NET and Java to embed reporting capabilities" | Confirmed |
| Runtime redistribution is royalty-free, and on what conditions | **Not confirmed.** SAP's licensing and Software Use Rights pages could not be read. The download carries its own license agreement, which must be read before we ship anything |
| Download needs an SAP account (S-user ID or SAP for Me) | **Not confirmed** |
| Supported on macOS | **Unconfirmed.** KBA 2006061 lists "SAP Crystal Reports for Eclipse" among products supported on macOS, but gives no version and no JDK. The supported-platforms matrix (PAM, KBA 2859510) was not readable. The Crystal Reports designer is Windows-only |
| JDK | A secondary source says OpenJDK is not supported from CR for Java 12.2.224 onward, and Oracle JDK is required. **Not confirmed.** This matters for licensing too, because Oracle JDK has its own terms |
| Modify and `saveAs` work in the JRC, and which .rpt version it writes | **Not confirmed** in SAP documentation we could read. The first fallback task is a 20-line Java probe on one synthetic fixture |

**Shape of the fallback:**
- A small Java CLI that offers move, resize, set-text and set-formula through the JRC. It runs on macOS if the probe works there, otherwise on Windows next to Crystal Reports.
- Our Rust `inspect` and `verify` still check its output.

**Trade-off:**
- SAP's engine rewrites the whole report. The byte-identical and "only the intended record" guarantees would no longer hold, and would need to be relaxed to "no unintended *semantic* change", which verify can still show.
- It also adds a JVM, a proprietary license, and a dependency on SAP's support policy.

## Risks / Trade-offs

- **R1 – Crystal Reports rejects re-encoded streams.**
  - Mitigation: roundtrip separates "our encoder is wrong" from "our edit is wrong".
  - The oracle pairs show whether Crystal Reports changes header bytes when content length changes (a hidden size or checksum field).
  - If still rejected, use D10.
- **R2 – rpt-rs can't write `Subdocument N/Contents`, or keeps the functions we need private.** This was confirmed by task 1.2. Mitigation: the D1 one-stream wrapper.
- **R3 – The text encoding is unknown, or can't store Vietnamese.**
  - Mitigation: probe it with synthetic Vietnamese text and the `base.text-long` oracle.
  - If a character can't be stored, refuse it with an error. Never write a substitute character.
  - If the format turns out to be a code page such as cp1258, the Vietnamese requirement fails and is reported as such, not worked around.
- **R4 – The upstream reader panics on bad input.** Mitigation: the D7 backstop plus the truncation and byte-flip tests.
- **R5 – Resize must also update `TwipRect`, or other derived fields** (for example a section height). Evidence so far: in every sampled `0x009e` record of `SportsTeams.rpt` and `02_product_catalog.rpt`, `bounds` is `[0, 0, 0, 0]` whatever the width and height, so resize leaves it alone. Mitigation: mirror whatever the `base.resized` oracle pair shows Crystal Reports changing. If Crystal Reports changes more than one record, the spec's "only the intended record" rule needs your decision before we go further.
- **R6 – Report content leaks** into the agent's context, the repo, or the reports. Mitigation: D9 rules, `--show-text` opt-in, redacted batch reasons, and a test that greps both reports for the fixtures' text.
- **R7 – The runtime for VS is older than the designer.** Mitigation: CHECKLIST records both versions, and tests the runtime on our output directly, not on a designer re-save.
- **R8 – Reusing the IV across different plaintexts** reuses the AES-CFB keystream. The key is a public engine constant, so no secrecy is lost. We accept this so the header record stays unchanged.
- **R9 – An upstream API break.** Mitigation: the pinned `rev` plus a committed `Cargo.lock`. Upgrading is a deliberate change.

## Migration Plan

This is a new standalone tool with nothing to migrate. Rollback means deleting the package. Gate outcomes decide what happens next:

| Gate result | Next step |
|---|---|
| Everything passes in the designer and the runtime | The spike succeeds. Plan the UI change on top of `edit` and `save` |
| Roundtrip fails | R1 investigation (time-boxed), then D10 |
| Roundtrip passes, but some edits fail | Fix those field semantics using the oracle pairs. Retry the gate for those operations only |
| The designer passes but the runtime fails | Version investigation (R7). This may limit which engines we support |

## Open Questions

- Should the subreport-write and API changes go upstream to rpt-rs as a pull request? This can be decided after the spike and affects only how we maintain the dependency.
- Should `DocumentSummaryInformation` (company, manager) be scrubbed too? That can be added later without changing this design.
