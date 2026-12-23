//! Tauri commands: translate between the webview and the report modules.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use rpt_model::Report;
use rpt_pages::{DrawOp, PagedDocument};
use serde::Serialize;
use tauri::State;

use rpt_save_spike::inspect::PartListing;
use rpt_save_spike::sections::Place;
use rpt_save_spike::session::{Command, EditSession, ObjectPosition, SaveSummary};

use crate::design_model::{self, DesignModel, Editing};
use crate::formula_check::{self, FormulaProblem};
use crate::fonts::{self, MissingFont};
use crate::parameters::{self, ParameterPrompt};
use crate::settings::{Language, RulerUnit, Settings};
use crate::{dataset_xml, preview, xml_data::XmlData};

pub struct AppState(pub Mutex<ViewerState>);

pub struct ViewerState {
    settings_path: PathBuf,
    settings: Settings,
    settings_warning: Option<String>,
    installed_families: Option<Vec<String>>,
    report: Option<OpenReport>,
    preview: Option<CachedPreview>,
}

struct OpenReport {
    path: String,
    /// Derived from the session's working bytes after every edit.
    report: Report,
    /// The reason is shown when the report opens read-only.
    session: Result<EditSession, String>,
}

const SUBREPORT_NOT_EDITABLE: &str = "This subreport cannot be edited: its streams do not line up with the subreport list.";

/// The last rendered preview; PDF export writes exactly these pages.
struct CachedPreview {
    document: PagedDocument,
}

impl ViewerState {
    pub fn new(settings_path: PathBuf) -> ViewerState {
        let (settings, settings_warning) = Settings::load(&settings_path);
        ViewerState {
            settings_path,
            settings,
            settings_warning,
            installed_families: None,
            report: None,
            preview: None,
        }
    }

    fn save_settings(&self) -> Result<(), String> {
        self.settings.save(&self.settings_path).map_err(|error| format!("Cannot save settings: {error}"))
    }

    fn open_report(&self) -> Result<&OpenReport, String> {
        self.report.as_ref().ok_or_else(|| "No report is open.".to_string())
    }

    fn part(&self, part_index: usize) -> Result<&Report, String> {
        let open = self.open_report()?;
        if part_index == 0 {
            return Ok(&open.report);
        }
        open.report
            .subreports
            .get(part_index - 1)
            .map(|subreport| subreport.report.as_ref())
            .ok_or_else(|| format!("There is no report part {part_index}."))
    }

    fn design(&self, part_index: usize) -> Result<DesignModel, String> {
        let report = self.part(part_index)?;
        let open = self.open_report()?;
        let part = match &open.session {
            Ok(session) if session.part_is_editable(part_index) => Some(&session.working().parts[part_index]),
            _ => None,
        };
        let listing = part.map(PartListing::of);
        let editing = match (&listing, part, &open.session) {
            (Some(listing), Some(part), _) => Editing::Allowed { listing, part },
            (_, _, Err(reason)) => Editing::ReadOnly(reason.clone()),
            (_, _, Ok(_)) => Editing::ReadOnly(SUBREPORT_NOT_EDITABLE.to_string()),
        };
        Ok(design_model::build(report, editing))
    }

    fn part_label(&self, part_index: usize) -> String {
        match (&self.report, part_index) {
            (_, 0) | (None, _) => "Main report".to_string(),
            (Some(open), index) => open.report.subreports[index - 1].name.clone(),
        }
    }
}

type Shared<'a> = State<'a, AppState>;

fn lock<'a>(state: &'a Shared) -> std::sync::MutexGuard<'a, ViewerState> {
    state.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    language: Language,
    recent_files: Vec<String>,
    /// Recent files that no longer exist on disk.
    missing_recent_files: Vec<String>,
    ruler_unit: RulerUnit,
    snap: bool,
    warning: Option<String>,
}

#[tauri::command]
pub fn load_settings(state: Shared) -> SettingsView {
    let mut viewer = lock(&state);
    SettingsView {
        language: viewer.settings.language,
        recent_files: viewer.settings.recent_files.clone(),
        missing_recent_files: viewer.settings.recent_files.iter().filter(|file| !Path::new(file).exists()).cloned().collect(),
        ruler_unit: viewer.settings.ruler_unit,
        snap: viewer.settings.snap,
        warning: viewer.settings_warning.take(),
    }
}

#[tauri::command]
pub fn set_ruler_unit(state: Shared, unit: RulerUnit) -> Result<(), String> {
    let mut viewer = lock(&state);
    viewer.settings.ruler_unit = unit;
    viewer.save_settings()
}

#[tauri::command]
pub fn set_language(state: Shared, language: Language) -> Result<(), String> {
    let mut viewer = lock(&state);
    viewer.settings.language = language;
    viewer.save_settings()
}

#[tauri::command]
pub fn set_menu(app: tauri::AppHandle, menu_state: crate::menu::MenuState) -> Result<(), String> {
    crate::menu::install(&app, &menu_state).map_err(|error| format!("Cannot update the menu: {error}"))
}

/// The menu as it should look at start-up, before the frontend has loaded.
pub fn initial_menu_state(state: Shared) -> crate::menu::MenuState {
    let viewer = lock(&state);
    crate::menu::MenuState {
        language: viewer.settings.language,
        recent_files: viewer.settings.recent_files.clone(),
        ruler_unit: viewer.settings.ruler_unit,
        snap: viewer.settings.snap,
        show_explorer: true,
        show_properties: true,
        report_open: false,
        section_move_up: false,
        section_move_down: false,
    }
}

/// Drops a file from the recent list; returns the list that is left.
#[tauri::command]
pub fn remove_recent_file(state: Shared, path: String) -> Result<Vec<String>, String> {
    let mut viewer = lock(&state);
    viewer.settings.remove_recent_file(&path);
    viewer.save_settings()?;
    Ok(viewer.settings.recent_files.clone())
}

#[tauri::command]
pub fn set_snap(state: Shared, snap: bool) -> Result<(), String> {
    let mut viewer = lock(&state);
    viewer.settings.snap = snap;
    viewer.save_settings()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedReport {
    path: String,
    file_name: String,
    parts: Vec<String>,
    missing_fonts: Vec<MissingFont>,
    xml_path: Option<String>,
    recent_files: Vec<String>,
}

/// Opens a report. A file that no longer exists is also dropped from the recent list.
#[tauri::command]
pub fn open_report(state: Shared, path: String) -> Result<OpenedReport, String> {
    let mut viewer = lock(&state);
    let report = match read_report(Path::new(&path)) {
        Ok(report) => report,
        Err(error) => {
            if !Path::new(&path).exists() {
                viewer.settings.remove_recent_file(&path);
                viewer.save_settings()?;
            }
            return Err(format!("Cannot open {}: {error}", file_name(&path)));
        }
    };
    let installed = viewer.installed_families.get_or_insert_with(fonts::installed_families).clone();
    let missing_fonts = fonts::missing_fonts(fonts::used_fonts(&report), &installed);
    let mut parts = vec!["Main report".to_string()];
    parts.extend(report.subreports.iter().map(|subreport| subreport.name.clone()));

    viewer.settings.add_recent_file(&path);
    viewer.save_settings()?;
    viewer.preview = None;
    let session = open_session(Path::new(&path));
    viewer.report = Some(OpenReport { path: path.clone(), report, session });
    Ok(OpenedReport {
        file_name: file_name(&path),
        parts,
        missing_fonts,
        xml_path: viewer.settings.report(&path).xml_path.clone(),
        recent_files: viewer.settings.recent_files.clone(),
        path,
    })
}

/// Reads the whole file into memory and closes it; the file is never written.
fn read_report(path: &Path) -> Result<Report, String> {
    let bytes = std::fs::read(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => "file not found".to_string(),
        _ => format!("cannot read file: {error}"),
    })?;
    decode_report(&bytes)
}

fn decode_report(bytes: &[u8]) -> Result<Report, String> {
    if bytes.is_empty() {
        return Err("not a Crystal Reports file: the file is empty".into());
    }
    let caught = std::panic::catch_unwind(|| rpt_reader::Rpt::read(bytes));
    match caught {
        Ok(Ok(rpt)) => Ok(rpt.report().clone()),
        Ok(Err(error)) => Err(rpt_save_spike::rpt_file::describe_open_error(error).to_string()),
        Err(_) => Err("internal decoder error (please report)".into()),
    }
}

fn open_session(path: &Path) -> Result<EditSession, String> {
    match std::panic::catch_unwind(|| EditSession::open(path)) {
        Ok(Ok(session)) => Ok(session),
        Ok(Err(error)) => Err(format!("This report opens read-only: {error:#}")),
        Err(_) => Err("This report opens read-only: internal decoder error (please report)".into()),
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

#[tauri::command]
pub fn design_model(state: Shared, part: usize) -> Result<DesignModel, String> {
    lock(&state).design(part)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    model: DesignModel,
    can_undo: bool,
    can_redo: bool,
    dirty: bool,
}

/// Runs one change on the session; a refused change returns its message and changes nothing.
fn edit(state: &Shared, part: usize, change: impl FnOnce(&mut EditSession) -> anyhow::Result<()>) -> Result<EditResult, String> {
    let mut viewer = lock(state);
    let open = viewer.report.as_mut().ok_or("No report is open.")?;
    let session = open.session.as_mut().map_err(|reason| reason.clone())?;
    change(session).map_err(|error| format!("{error:#}"))?;
    open.report = decode_report(&session.working().bytes)?;
    let (can_undo, can_redo, dirty) = (session.can_undo(), session.can_redo(), session.is_dirty());
    viewer.preview = None;
    Ok(EditResult { model: viewer.design(part)?, can_undo, can_redo, dirty })
}

#[tauri::command]
pub fn move_objects(state: Shared, part: usize, objects: Vec<ObjectPosition>) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::Move { part, objects }))
}

#[tauri::command]
pub fn resize_object(state: Shared, part: usize, name: String, left: i32, top: i32, width: i32, height: i32) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::Resize { part, name, left, top, width, height }))
}

#[tauri::command]
pub fn set_text_run(state: Shared, part: usize, name: String, run: usize, text: String) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::SetText { part, name, run, text }))
}

#[tauri::command]
pub fn set_formula(state: Shared, part: usize, formula: String, text: String) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::SetFormula { part, formula, text }))
}

#[tauri::command]
pub fn resize_section(state: Shared, part: usize, section: String, height: i32) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::ResizeSection { part, section, height }))
}

/// Moves `section` before or after `target`, a section of the same area.
#[tauri::command]
pub fn move_section(state: Shared, part: usize, section: String, target: String, after: bool) -> Result<EditResult, String> {
    let place = if after { Place::After(target) } else { Place::Before(target) };
    edit(&state, part, |session| session.apply(&Command::MoveSection { part, section, place }))
}

#[tauri::command]
pub fn shift_section(state: Shared, part: usize, section: String, dy: i32) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::ShiftSection { part, section, dy }))
}

/// Lines are counted from 0.
#[tauri::command]
pub fn add_line(state: Shared, part: usize, name: String, after: usize, text: String) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::AddLine { part, name, after, text }))
}

#[tauri::command]
pub fn delete_line(state: Shared, part: usize, name: String, line: usize) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::DeleteLine { part, name, line }))
}

#[tauri::command]
pub fn set_line_spacing(state: Shared, part: usize, name: String, multiple: f64) -> Result<EditResult, String> {
    edit(&state, part, |session| session.apply(&Command::SetLineSpacing { part, name, multiple }))
}

#[tauri::command]
pub fn undo(state: Shared, part: usize) -> Result<EditResult, String> {
    edit(&state, part, EditSession::undo)
}

#[tauri::command]
pub fn redo(state: Shared, part: usize) -> Result<EditResult, String> {
    edit(&state, part, EditSession::redo)
}

#[tauri::command]
pub fn check_formula(state: Shared, part: usize, formula: String, text: String) -> Result<Vec<FormulaProblem>, String> {
    let viewer = lock(&state);
    Ok(formula_check::check(viewer.part(part)?, &formula, &text))
}

/// Writes the edited report to `path` after the save dialog confirmed any replacement, then
/// continues from the saved file.
#[tauri::command]
pub fn save_as(state: Shared, path: String) -> Result<SaveSummary, String> {
    let mut viewer = lock(&state);
    let open = viewer.report.as_mut().ok_or("No report is open.")?;
    let session = open.session.as_mut().map_err(|reason| reason.clone())?;
    let summary = session.save_as(Path::new(&path), true).map_err(|error| format!("{error:#}"))?;
    open.path = path.clone();
    viewer.preview = None;
    viewer.settings.add_recent_file(&path);
    viewer.save_settings()?;
    Ok(summary)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterForm {
    prompts: Vec<ParameterPrompt>,
    remembered: BTreeMap<String, Vec<String>>,
}

#[tauri::command]
pub fn parameter_form(state: Shared, part: usize) -> Result<ParameterForm, String> {
    let mut viewer = lock(&state);
    let prompts = parameters::prompts(viewer.part(part)?);
    let label = viewer.part_label(part);
    let path = viewer.open_report()?.path.clone();
    let remembered = viewer.settings.report(&path).parameters.get(&label).cloned().unwrap_or_default();
    Ok(ParameterForm { prompts, remembered })
}

#[tauri::command]
pub fn set_xml_path(state: Shared, xml_path: Option<String>) -> Result<(), String> {
    let mut viewer = lock(&state);
    let path = viewer.open_report()?.path.clone();
    viewer.settings.report(&path).xml_path = xml_path;
    viewer.preview = None;
    viewer.save_settings()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInfo {
    page_count: usize,
    notes: Vec<PreviewNote>,
}

#[derive(Serialize)]
pub struct PreviewNote {
    source: Option<String>,
    message: String,
}

#[tauri::command]
pub fn render_preview(state: Shared, part: usize, values: BTreeMap<String, Vec<String>>) -> Result<PreviewInfo, String> {
    let mut viewer = lock(&state);
    let report_path = viewer.open_report()?.path.clone();
    let xml_path = viewer.settings.report(&report_path).xml_path.clone();
    let part_report = viewer.part(part)?;
    let parsed = parameters::parse_values(&parameters::prompts(part_report), &values)?;

    let data_set = match &xml_path {
        Some(xml_path) => {
            let xml = std::fs::read_to_string(xml_path)
                .map_err(|error| format!("Cannot read {}: {error}", file_name(xml_path)))?;
            dataset_xml::parse(&xml)?
        }
        None => dataset_xml::DataSet::default(),
    };
    let data = XmlData::load(&data_set, part_report, xml_path.is_some())?;
    let document = preview::render(part_report, &data, parsed)?;

    let mut notes: Vec<PreviewNote> =
        data.notes.iter().map(|message| PreviewNote { source: None, message: message.clone() }).collect();
    notes.extend(document.diagnostics.iter().map(|diagnostic| PreviewNote {
        source: diagnostic.source.clone(),
        message: without_cli_hint(&diagnostic.message),
    }));
    let info = PreviewInfo { page_count: document.pages.len(), notes };

    let label = viewer.part_label(part);
    viewer.settings.report(&report_path).parameters.insert(label, values.clone());
    viewer.save_settings()?;
    viewer.preview = Some(CachedPreview { document });
    Ok(info)
}

/// rpt-rs points at its own CLI (e.g. "(`rpt inputs <file>` lists them)"), which this app does not have.
fn without_cli_hint(message: &str) -> String {
    match (message.find(" (`rpt "), message.find(" `rpt ")) {
        (Some(start), _) => {
            let end = message[start..].find(')').map(|offset| start + offset + 1).unwrap_or(message.len());
            format!("{}{}", &message[..start], &message[end..])
        }
        _ => message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cli_hint_is_removed() {
        let message = "0 of 3 row(s) kept. If so, check their values (`rpt inputs <file>` lists them) — a default";
        assert_eq!(super::without_cli_hint(message), "0 of 3 row(s) kept. If so, check their values — a default");
        assert_eq!(super::without_cli_hint("plain"), "plain");
    }

    #[test]
    fn damaged_file_gives_an_error_not_a_panic() {
        let bytes = std::fs::read(crate::test_support::fixture_path("SportsTeams.rpt")).unwrap();
        let dir = std::env::temp_dir().join(format!("rpt-viewer-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let truncated = dir.join("d.rpt");
        std::fs::write(&truncated, &bytes[..bytes.len() / 3]).unwrap();
        assert!(super::read_report(&truncated).is_err());
        std::fs::write(&truncated, b"").unwrap();
        assert!(super::read_report(&truncated).unwrap_err().starts_with("not a Crystal Reports file"));
        assert_eq!(super::read_report(&dir.join("missing.rpt")).unwrap_err(), "file not found");
    }

    #[test]
    fn viewing_leaves_report_and_xml_untouched() {
        use crate::test_support::{fixture_path, synthetic_path};
        let report_path = fixture_path("Top5USAsubCanada.rpt");
        let xml_path = synthetic_path("Top5USAsubCanada.xml");
        let fingerprint = |path: &std::path::Path| {
            (std::fs::read(path).unwrap(), std::fs::metadata(path).unwrap().modified().unwrap())
        };
        let before = (fingerprint(&report_path), fingerprint(&xml_path));

        let report = super::read_report(&report_path).unwrap();
        let _ = crate::design_model::build(&report, crate::design_model::Editing::ReadOnly(String::new()));
        let data_set = crate::dataset_xml::parse(&std::fs::read_to_string(&xml_path).unwrap()).unwrap();
        let data = crate::xml_data::XmlData::load(&data_set, &report, true).unwrap();
        let document = crate::preview::render(&report, &data, Default::default()).unwrap();
        let pdf = std::env::temp_dir().join(format!("rpt-viewer-readonly-{}.pdf", std::process::id()));
        crate::preview::export_pdf(&document, &pdf).unwrap();
        std::fs::remove_file(&pdf).unwrap();

        assert!(before == (fingerprint(&report_path), fingerprint(&xml_path)));
    }

    #[test]
    fn edits_and_save_as_leave_the_opened_file_untouched() {
        use rpt_save_spike::session::{Command, ObjectPosition};
        let report_path = crate::test_support::fixture_path("02_product_catalog.rpt");
        let fingerprint = || (std::fs::read(&report_path).unwrap(), std::fs::metadata(&report_path).unwrap().modified().unwrap());
        let before = fingerprint();

        let mut session = super::open_session(&report_path).unwrap();
        let text = rpt_save_spike::inspect::PartListing::of(&session.working().parts[0]).object("Text3").unwrap().clone();
        let moved = ObjectPosition { name: text.name.clone(), left: text.left + 15, top: text.top };
        session.apply(&Command::Move { part: 0, objects: vec![moved] }).unwrap();
        assert!(session.save_as(&report_path, true).is_err());
        let output = std::env::temp_dir().join(format!("rpt-viewer-saved-{}.rpt", std::process::id()));
        let summary = session.save_as(&output, true).unwrap();
        assert_eq!(summary.parts[0].objects[0].name, text.name);
        std::fs::remove_file(&output).unwrap();

        assert!(before == fingerprint());
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageView {
    page: serde_json::Value,
    images: BTreeMap<String, String>,
}

#[tauri::command]
pub fn preview_page(state: Shared, page_index: usize) -> Result<PageView, String> {
    let viewer = lock(&state);
    let cached = viewer.preview.as_ref().ok_or("No preview has been rendered.")?;
    let page = cached.document.pages.get(page_index).ok_or_else(|| format!("There is no page {}.", page_index + 1))?;
    let mut images = BTreeMap::new();
    for op in &page.ops {
        if let DrawOp::Image(image) = op
            && let Some(asset) = cached.document.assets.get(&image.image_id)
        {
            let encoded = base64::engine::general_purpose::STANDARD.encode(&asset.bytes);
            images.insert(image.image_id.clone(), format!("data:{};base64,{encoded}", asset.media_type));
        }
    }
    let page = serde_json::to_value(page).map_err(|error| error.to_string())?;
    Ok(PageView { page, images })
}

#[tauri::command]
pub fn export_pdf(state: Shared, path: String) -> Result<(), String> {
    let viewer = lock(&state);
    let cached = viewer.preview.as_ref().ok_or("Render the preview before exporting.")?;
    preview::export_pdf(&cached.document, Path::new(&path))
}
