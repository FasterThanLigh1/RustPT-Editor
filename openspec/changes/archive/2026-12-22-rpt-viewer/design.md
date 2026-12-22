## Context

- The repo is one crate, `rpt-save-spike`: the `rpt` CLI and a library (`RptFile`, `ReportPart`, `save::write_atomically`, ...) built on rpt-rs pinned at `3f5beb5`.
- `RptFile::open` reads the whole file into memory and never writes it.
- rpt-rs at the same commit also has the full render stack. These are the parts this design uses:
  - **rpt-model** (serde feature): the `Report` model, including areas → sections → objects, the database tables and links, formulas, parameters and subreports.
  - **rpt-render**: `render_with(report, RenderOptions { datasource, params, scope, fonts, .. })` returns a `PagedDocument` plus `diagnostics`.
  - **rpt-pages**: the serde Page IR. Pages hold `DrawOp`s (Text, Rect, Ellipse, Line, Polygon, Image) in twips. Each text run is one already-broken line, with its bounds, font and alignment.
  - **rpt-render-pdf**: `PdfBackend` with krilla and font subsetting.
  - **rpt-data**: the `RowSource` trait (`columns()`, `rows()`; flat rows keyed by `alias.field`) and the `ScopeData` trait (`rows_for(&Report)`, used for subreports). `Parameters` is a `HashMap<String, Value>`.
  - **rpt-query**: `build_query_for_report(report, .., Dialect::Sqlite)` builds one joined `SELECT` from the report's table links.
  - **rpt-db-sqlite**: `SqliteSource::run_query(&rusqlite::Connection, &SqlQuery)` re-types every text cell to the report's declared field type.
  - **rpt-text**: `FontDb::with_system_fonts().inventory()` lists installed families.
- Gaps at this commit:
  - rpt-layout does not draw FieldHeading, OlapGrid, Map, Flash, Deferred or Unknown objects. It reports them in one aggregated diagnostic.
  - A `RowSource` is a single joined row stream, so joining several DataSet tables is up to the caller.

## Goals / Non-Goals

**Goals:**
- All report logic in Rust, testable with `cargo test` and no window. The webview only draws JSON it receives.
- Reuse rpt-rs for layout, pagination, formulas, joins and PDF. Write our own code only for the DataSet XML, the design-view model, the font check and the app glue.

**Non-Goals:**
- Fixing rpt-render fidelity gaps, other than the FieldHeading conversion (D5).
- Saved data inside the .rpt, editing, live databases, Linux, signing, auto-update.
- Frontend unit tests. The frontend is thin and is checked by `vue-tsc`, by the agent's macOS smoke run, and by the PO's gate.

## Decisions

### D1. Layout: a Cargo workspace with the app in `app/`
- The root `Cargo.toml` gains `[workspace] members = [".", "app/src-tauri"]`. The root crate and the CLI stay as they are.
- `app/` holds the Vite + Vue 3 + TS project.
- `app/src-tauri` is the crate `rpt-viewer`: a lib with the modules below, plus a thin `main.rs`.
- Tauri commands live in one `commands.rs` and only translate types and errors. Everything else is plain Rust with tests.
- *Alternatives:* putting the viewer modules into the root crate (rejected: the CLI would pull in krilla and SQLite); a separate core crate (rejected: one more crate for no current need).

### D2. Preview and PDF use rpt-render as it is
- The preview calls `render_with` for the selected part, with `RenderSource::Rows(&xml_rows)`, `scope: Some(&xml_scope)`, the user's `params` and `FontSource::System`.
- The last rendered `PagedDocument` is kept in app state; page requests and the PDF export use it.
- PDF export runs `PdfBackend` on that same cached document, so the PDF matches the preview exactly. It writes through the existing `save::write_atomically`, so a failed export leaves no partial file.
- *Alternatives:* our own layout engine (rejected: months of work that rpt-rs already did); SAP's Java SDK (rejected: needs a JVM and a licence, and is not portable to macOS).

### D3. Pages are drawn as SVG from the Page IR
- `preview_page(n)` returns one page's Page IR as JSON. Image assets are sent once, as data URLs.
- Vue draws each page as an `<svg>` with a viewBox in twips. Text runs become `<text>` elements anchored by their alignment inside their bounds. Zoom is a CSS scale of the SVG.
- *Alternatives:*
  - Show the PDF in the webview's own viewer (rejected: WebView2 and WKWebView behave differently, and zoom and navigation would not match the design view).
  - Rasterize pages in Rust (rejected: no raster backend at this commit).

### D4. DataSet XML is loaded into in-memory SQLite and joined by rpt-rs
`dataset_xml.rs` parses the file with `roxmltree`. It handles:
- the plain DataSet form: root `<NewDataSet>` (any name), an optional `xs:schema` child that is skipped, then one element per row, named after its table, with one child element per column;
- the `diffgr:diffgram` wrapper, by stepping into its first data child;
- a missing column element, which becomes SQL NULL.

`xml_data.rs` then:
1. Opens a `rusqlite` in-memory connection, using the same rusqlite version rpt-db-sqlite pins.
2. Creates one all-TEXT table per DataSet table. Each is named so it matches what `build_query_for_report` emits for the report table it feeds; schema qualifiers are handled by `ATTACH ':memory:' AS <schema>`.
3. Matches each report table to a DataSet table by `name`, then by `alias`, ignoring case.
4. Treats a command table (SQL command) as a plain table under its alias. It works on a cloned model with `command_text` cleared, because Crystal Reports binds an ADO.NET DataSet table in place of the command.
5. Builds the query with `build_query_for_report(report, &[], None, &command_params, Dialect::Sqlite)` and runs it with `SqliteSource::run_query`. The result is the `RowSource`. Type conversion uses rpt-data's own `cell_to_value` against the declared field types.
6. Applies record selection, sorting and grouping in the rpt-data pipeline, as for any source.

Subreports: `XmlScope` implements `ScopeData` by running the same steps for the subreport's `Report` on the same connection.

Error handling:
- A report table with no DataSet table is created empty and noted in "Rendering notes".
- Malformed XML: the roxmltree error with its line number.
- An unconvertible value: rpt-data quietly turns such a cell into text or null and counts it per column, without row numbers, and `SqliteSource` does not report it at all. So before rendering, a pre-check runs `cell_to_value_reporting` on every XML cell against the report's declared `DbFieldDef.value_type`. The first coercion stops the preview with the table, the 1-based row and the column.

*Alternatives:*
- Write our own join over the link graph (rejected: it would duplicate rpt-query's inner, left and right joins and multi-field links).
- Feed only the first table (rejected: wrong for every multi-table report).
- Read the XSD for types (rejected: the report already declares each field's type, and that is what Crystal Reports converts to).

This is not a live database connection: SQLite runs in process, in memory, on data from the chosen file, and is dropped after each render.

### D5. Field headings become text objects before rendering
- `preview.rs` clones the part's `Report`. Each `FieldHeading(FieldHeadingObject { text, max_lines, font_color, reading_order, .. })` becomes `Text(TextObject { text, max_lines, font_color, reading_order, ..Default::default() })` with the same bounds, border and format.
- The design view does not need this; it draws headings as text.
- `shortcut: converts locally because rpt-layout at 3f5beb5 skips headings, drop it when the pin moves to a commit that renders them`.

### D6. Design view: a small Rust view model, drawn as positioned HTML with SVG for lines and boxes
- `design_model.rs` turns a part's `Report` into `DesignModel { page_width, margins, sections: [{ label, height, suppressed, objects: [...] }], explorer }`. Each object carries `{ name, kind, bounds, label, font, line_style, unsupported }`, all in twips.
- Labels follow Crystal Reports:
  - text objects show their display text, and field headings their text;
  - field objects show `{alias.field}`, `{@formula}`, `{?param}` or `{#running total}`;
  - unsupported kinds show their kind and name.
- Section labels follow Crystal Reports' naming ("Report Header a" when an area has several sections).
- The explorer lists tables with their fields, formulas with their text and syntax, parameters, running totals and groups, all taken from the model.
- Vue draws each section as a band of absolutely positioned elements, so CSS borders, fonts and alignment map one to one. Lines and boxes go in an SVG layer. The rulers are SVGs that share the zoom factor and stay in place with sticky positioning.
- Unsupported objects get a dashed border, the label and a lock glyph.
- *Alternative:* send the whole serde `Report` and build labels in TypeScript (rejected: it ties the frontend to rpt-model's shape and moves logic out of reach of `cargo test`).

### D7. Font check: exact family match against the system inventory
- `fonts.rs` collects every face name used by object fonts and text-run fonts in the main report and all subreports.
- It compares them, ignoring case, with `FontDb::with_system_fonts().inventory()` families, and returns `[{ font, uses: [{ part, object }] }]`.
- `FontDb::query` is not used, because it falls back to a generic family and would hide missing fonts.
- The comparison is a pure function over (used faces, installed families), tested without real system fonts.

### D8. Settings in one JSON file in the app data folder
- `settings.rs` reads and writes `settings.json` in Tauri's `app_data_dir`. It holds the recent files (at most 10), the ruler unit, and a per-report-path record of the XML path and the last parameter values.
- Writes are atomic (temp file, then rename). A corrupt file is replaced with defaults and a one-line warning.
- *Alternative:* `tauri-plugin-store` (rejected: one more plugin for a 30-line file).

### D9. Parameter prompt
- `open_report` returns each part's parameters as `{ name, prompt, type, default, allow_multiple, allow_null }`. Values from settings are merged over the defaults.
- The dialog validates values on the frontend against the type, and Rust parses them again into `Value`s.
- Multi-value parameters take one value per line. Range parameters get a from and a to field.
- Values also go to `build_query_for_report` as command parameters when a command table declares them.

### D10. Read-only and offline enforcement
- Rust opens report files only through `RptFile::open`, which reads the bytes and closes the file. XML files are read with `fs::read`.
- The only writes are `settings.json` and the PDF. A test checks that the bytes and modification time of a fixture are unchanged after open, preview and export.
- Capabilities allow only `dialog:open`, `dialog:save` and drag-drop events. No `fs` or `http` plugin.
- The CSP is `default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'`.
- No updater plugin.

### D11. UI
- One window, with a toolbar holding Open, the recent list, the report switcher, Design and Preview tabs, zoom and the unit toggle.
- The font warning bar sits under the toolbar when needed. The explorer is a left sidebar in the design view.
- The preview toolbar holds page navigation, the XML picker, Parameters and Export PDF. "Rendering notes" is a collapsible list under it.
- Plain CSS with system colours, following CLAUDE.md: no UI library, no gradients, no nested cards, no secondary descriptions.

## Risks / Trade-offs

- **SVG text metrics differ slightly from rpt-render's shaping**, so text may sit a little off in the webview. → Lines are already broken and positioned by the layout, so the error is within a line, never a reflow. The PDF is the reference output, and the PO's gate compares both.
- **The SQL from `build_query_for_report` may not name tables the way our SQLite tables are created**, for example with catalog qualifiers or quoting. → Tests over every public fixture assert that each generated query runs against tables loaded from synthetic XML. The loader derives table names from the generated query's tables, not by guessing.
- **Fidelity gaps in rpt-render** (charts, cross-tabs, some formatting) would look like viewer bugs. → They are listed under "Rendering notes" from `PagedDocument.diagnostics`, so the PO can tell them apart at the gate.
- **The DataSet XML may differ from what CR itself would show for the same data** (null handling, date formats without a timezone). → Values are parsed with rpt-data's `cell_to_value`, the same path the SQLite source uses. The PO checks with their own XML at the gate.
- **Large XML files** (100k+ rows) load into memory. → Accepted for a viewer. `shortcut: in-memory SQLite and a whole-document parse, switch to streaming if real files exceed a few hundred MB`.
- **Unsupported objects leave blank space in the preview.** → Accepted (proposal assumption 4); they appear in "Rendering notes".
- **Patient data:** the viewer shows real data only on the PO's machine. → No network, settings stay local, the agent never opens real reports or XML, and fixtures stay public or synthetic.
- **The Windows build is untested by the agent.** → BUILD.md gives exact steps, and the code avoids platform-specific APIs except Tauri's.

## Migration Plan

Nothing to migrate. The CLI keeps working; `cargo test` at the root now runs both crates. Rollback means removing `app/` and the workspace table.
