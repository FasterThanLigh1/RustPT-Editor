## Why

rpt-save-spike proved in Crystal Reports that we can read and save .rpt files. The next step is to show a report the way Crystal Reports does, before any editing UI exists. A read-only desktop viewer lets the PO check the design view and preview side by side with Crystal Reports on macOS and Windows. That check tells us whether our model and rendering are faithful enough to build an editor on.

## What Changes

- Add a Tauri 2 desktop app (Vue 3 + TypeScript frontend) in `app/`. It never writes to a report file.
- Open a .rpt file with a file dialog or by dropping it on the window. A recent files list holds the last 10 files.
- A report switcher lists the main report and each subreport by name.
- Design view: sections in order with their names and heights, objects at their design positions, a horizontal and a vertical ruler (centimetres or inches, by a toggle), zoom, and a field explorer. The explorer lists database fields, formulas (with their text, read-only), parameters, running totals and groups.
- Unsupported objects (OLAP grids, maps, Flash, deferred and unknown objects) appear as labelled boxes with a lock icon.
- Page preview: the user picks a local ADO.NET DataSet XML file for the report's data. If the report has parameters, a dialog asks for their values first; each field is pre-filled with the last value used for this file, or with the saved default. Pages are drawn from rpt-rs's renderer, with page navigation and zoom.
- PDF export of the preview, written to a path the user picks in a save dialog.
- A warning bar names every font the report uses that is not installed, and lists the objects that use it.
- Add `BUILD.md` with Windows build steps (Rust, WebView2, Node, `npm run tauri build`). Unsigned builds are fine.
- The existing `rpt` CLI keeps working unchanged.

## Capabilities

### New Capabilities
- `viewer-shell`: opening files (dialog, drag and drop, recent files), the report switcher, the read-only guarantee and error display.
- `design-view`: sections, objects, rulers, zoom, the field explorer, and unsupported objects shown as locked boxes.
- `report-preview`: DataSet XML data, the parameter prompt, page preview and PDF export.
- `font-check`: detecting and naming fonts the report uses that are not installed.

### Modified Capabilities
None. `rpt-read`, `rpt-write` and `rpt-scrub` keep their requirements. The viewer reuses the reader code but does not change its behaviour.

## Impact

- **Code:** the repo becomes a Cargo workspace. The root crate `rpt-save-spike` stays as the core library and the CLI. A new crate `app/src-tauri` holds the Tauri commands. The Vue frontend lives in `app/src`.
- **Dependencies:** the new crate `app/src-tauri` adds Tauri 2 plus its dialog plugin and the rpt-rs crates `rpt-render`, `rpt-model`, `rpt-pages`, `rpt-data` and `rpt-text`, all at the pinned rev `3f5beb5` (MPL-2.0). It also adds `roxmltree` to read the XML. The frontend adds Vue 3, Vite and TypeScript.
- **Platforms:** macOS (where it is developed) and Windows 10/11 (built by the PO). Linux is not targeted.
- **Privacy:** the app makes no network requests (no updater, no telemetry; the CSP blocks remote content). Recent files, chosen XML paths and parameter values are stored only in the app data folder on the user's machine. Real reports are never used as fixtures or opened during development; only public fixtures and synthetic XML are.

## Assumptions (for the PO to confirm when approving)

1. **Renderer:** the preview uses rpt-rs's `rpt-render` at the pinned commit as it is. Where it falls short, we show its own diagnostics in a "Rendering notes" list rather than fixing the renderer. The one exception is field headings: this commit does not draw them, so we turn each one into an equivalent text object before rendering.
2. **Data:** the preview takes its data only from the chosen XML file. Saved data stored inside the .rpt file is not used. DataSet tables are matched to the report's tables by name, and columns to fields by name, ignoring case. Subreports read their tables from the same XML file. Each value is converted to the type the report declares for that field. A value that cannot be converted gives an error naming the table, row and column.
3. **No XML chosen:** the preview still renders, with zero rows, so headers and footers can be compared.
4. **Unsupported objects in the preview:** the renderer does not place them, so the preview leaves their space empty and they appear in the "Rendering notes" list. The labelled locked boxes appear in the design view.
5. **Missing fonts:** a font counts as missing when no installed font family has the same name, ignoring case. The preview and the PDF still render with the renderer's fallback font.
6. **Remembered per file** (keyed by full path): the XML path and the last parameter values.
7. **A table missing from the XML** gets zero rows and is listed under "Rendering notes".
8. **Ruler unit:** a cm/in toggle, centimetres by default, rather than reading the OS measurement setting.
9. **Sorting, grouping and record selection** come from the report as rpt-render applies them. The XML is not filtered or sorted by us.
