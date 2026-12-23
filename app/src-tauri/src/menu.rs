//! The native menu bar. Every item sends its id to the frontend as a `menu` event; the frontend
//! owns what each command does, so the toolbar and the menu always behave the same.

use serde::Deserialize;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, Submenu, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Runtime};

use crate::settings::Language;

/// What the menu shows besides its fixed items; sent by the frontend whenever one of these changes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuState {
    pub language: Language,
    pub recent_files: Vec<String>,
    pub ruler_unit: crate::settings::RulerUnit,
    pub snap: bool,
    pub show_explorer: bool,
    pub show_properties: bool,
    pub report_open: bool,
    /// Whether the selected section can move up or down within its area.
    pub section_move_up: bool,
    pub section_move_down: bool,
}

pub const RECENT_PREFIX: &str = "recent:";

pub fn install<R: Runtime>(app: &AppHandle<R>, state: &MenuState) -> tauri::Result<()> {
    app.set_menu(build(app, state)?)?;
    Ok(())
}

pub fn forward_events<R: Runtime>(app: &AppHandle<R>) {
    app.on_menu_event(|app, event| {
        let _ = app.emit("menu", event.id().0.clone());
    });
}

fn build<R: Runtime>(app: &AppHandle<R>, state: &MenuState) -> tauri::Result<Menu<R>> {
    let text = Labels::for_language(state.language);
    let mut menu = MenuBuilder::new(app);
    if cfg!(target_os = "macos") {
        menu = menu.item(&app_menu(app, &text)?);
    }
    menu.item(&file_menu(app, state, &text)?)
        .item(&edit_menu(app, state, &text)?)
        .item(&view_menu(app, state, &text)?)
        .item(&format_menu(app, state, &text)?)
        .build()
}

fn app_menu<R: Runtime>(app: &AppHandle<R>, text: &Labels) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, "RPT Designer")
        .about(None)
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&item(app, "quit", text.quit, Some("CmdOrCtrl+Q"), true)?)
        .build()
}

fn file_menu<R: Runtime>(app: &AppHandle<R>, state: &MenuState, text: &Labels) -> tauri::Result<Submenu<R>> {
    let open = state.report_open;
    let mut recent = SubmenuBuilder::new(app, text.open_recent);
    if state.recent_files.is_empty() {
        recent = recent.item(&item(app, "recent-none", text.no_recent_files, None, false)?);
    }
    for (index, path) in state.recent_files.iter().enumerate() {
        recent = recent.item(&item(app, format!("{RECENT_PREFIX}{index}"), &recent_label(path), None, true)?);
    }
    let mut file = SubmenuBuilder::new(app, text.file)
        .item(&item(app, "open", text.open, Some("CmdOrCtrl+O"), true)?)
        .item(&recent.build()?)
        .separator()
        .item(&item(app, "save-as", text.save_as, Some("CmdOrCtrl+Shift+S"), open)?)
        .item(&item(app, "export-pdf", text.export_pdf, Some("CmdOrCtrl+E"), open)?);
    if !cfg!(target_os = "macos") {
        file = file.separator().item(&item(app, "quit", text.quit, Some("CmdOrCtrl+Q"), true)?);
    }
    file.build()
}

/// Undo, redo and select all are app commands (the frontend passes them to a focused text field);
/// cut, copy and paste stay native so every text field keeps working.
fn edit_menu<R: Runtime>(app: &AppHandle<R>, state: &MenuState, text: &Labels) -> tauri::Result<Submenu<R>> {
    SubmenuBuilder::new(app, text.edit)
        .item(&item(app, "undo", text.undo, Some("CmdOrCtrl+Z"), true)?)
        .item(&item(app, "redo", text.redo, Some("CmdOrCtrl+Shift+Z"), true)?)
        .separator()
        .cut_with_text(text.cut)
        .copy_with_text(text.copy)
        .paste_with_text(text.paste)
        .item(&item(app, "select-all", text.select_all, Some("CmdOrCtrl+A"), true)?)
        .separator()
        .item(&item(app, "deselect-all", text.deselect, None, state.report_open)?)
        .build()
}

fn view_menu<R: Runtime>(app: &AppHandle<R>, state: &MenuState, text: &Labels) -> tauri::Result<Submenu<R>> {
    let open = state.report_open;
    let language = SubmenuBuilder::new(app, text.language)
        .item(&check(app, "language-en", "English", state.language == Language::En)?)
        .item(&check(app, "language-vi", "Tiếng Việt", state.language == Language::Vi)?)
        .build()?;
    let unit = state.ruler_unit;
    SubmenuBuilder::new(app, text.view)
        .item(&item(app, "show-design", text.design, Some("CmdOrCtrl+1"), open)?)
        .item(&item(app, "show-preview", text.preview, Some("CmdOrCtrl+2"), open)?)
        .separator()
        .item(&item(app, "zoom-in", text.zoom_in, Some("CmdOrCtrl+="), open)?)
        .item(&item(app, "zoom-out", text.zoom_out, Some("CmdOrCtrl+-"), open)?)
        .item(&item(app, "zoom-actual", text.actual_size, Some("CmdOrCtrl+0"), open)?)
        .item(&item(app, "zoom-fit", text.fit_width, None, open)?)
        .separator()
        .item(&check(app, "unit-cm", text.centimetres, unit == crate::settings::RulerUnit::Cm)?)
        .item(&check(app, "unit-in", text.inches, unit == crate::settings::RulerUnit::In)?)
        .item(&check(app, "snap", text.snap_to_grid, state.snap)?)
        .separator()
        .item(&check(app, "toggle-explorer", text.field_explorer, state.show_explorer)?)
        .item(&check(app, "toggle-properties", text.properties, state.show_properties)?)
        .separator()
        .item(&language)
        .build()
}

fn format_menu<R: Runtime>(app: &AppHandle<R>, state: &MenuState, text: &Labels) -> tauri::Result<Submenu<R>> {
    let open = state.report_open;
    let align = SubmenuBuilder::new(app, text.align)
        .item(&item(app, "align-lefts", text.lefts, None, open)?)
        .item(&item(app, "align-centres", text.centres, None, open)?)
        .item(&item(app, "align-rights", text.rights, None, open)?)
        .separator()
        .item(&item(app, "align-tops", text.tops, None, open)?)
        .item(&item(app, "align-middles", text.middles, None, open)?)
        .item(&item(app, "align-bottoms", text.bottoms, None, open)?)
        .build()?;
    let section = SubmenuBuilder::new(app, text.section)
        .item(&item(app, "section-move-up", text.move_up, Some("Alt+Up"), state.section_move_up)?)
        .item(&item(app, "section-move-down", text.move_down, Some("Alt+Down"), state.section_move_down)?)
        .build()?;
    SubmenuBuilder::new(app, text.format)
        .item(&align)
        .item(&section)
        .item(&item(app, "edit-text", text.edit_text, None, open)?)
        .build()
}

fn item<R: Runtime>(
    app: &AppHandle<R>,
    id: impl Into<tauri::menu::MenuId>,
    label: &str,
    accelerator: Option<&str>,
    enabled: bool,
) -> tauri::Result<tauri::menu::MenuItem<R>> {
    let mut builder = MenuItemBuilder::with_id(id, label).enabled(enabled);
    if let Some(accelerator) = accelerator {
        builder = builder.accelerator(accelerator);
    }
    builder.build(app)
}

fn check<R: Runtime>(app: &AppHandle<R>, id: &str, label: &str, checked: bool) -> tauri::Result<tauri::menu::CheckMenuItem<R>> {
    CheckMenuItemBuilder::with_id(id, label).checked(checked).build(app)
}

/// The file name, then its folder so two files with the same name stay apart.
fn recent_label(path: &str) -> String {
    let parts: Vec<&str> = path.rsplit(['/', '\\']).filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [name, folder, ..] => format!("{name} — {folder}"),
        [name] => name.to_string(),
        [] => path.to_string(),
    }
}

struct Labels {
    file: &'static str,
    open: &'static str,
    open_recent: &'static str,
    no_recent_files: &'static str,
    save_as: &'static str,
    export_pdf: &'static str,
    quit: &'static str,
    edit: &'static str,
    undo: &'static str,
    redo: &'static str,
    cut: &'static str,
    copy: &'static str,
    paste: &'static str,
    select_all: &'static str,
    deselect: &'static str,
    view: &'static str,
    design: &'static str,
    preview: &'static str,
    zoom_in: &'static str,
    zoom_out: &'static str,
    actual_size: &'static str,
    fit_width: &'static str,
    centimetres: &'static str,
    inches: &'static str,
    snap_to_grid: &'static str,
    field_explorer: &'static str,
    properties: &'static str,
    language: &'static str,
    format: &'static str,
    align: &'static str,
    lefts: &'static str,
    centres: &'static str,
    rights: &'static str,
    tops: &'static str,
    middles: &'static str,
    bottoms: &'static str,
    edit_text: &'static str,
    section: &'static str,
    move_up: &'static str,
    move_down: &'static str,
}

impl Labels {
    fn for_language(language: Language) -> Labels {
        match language {
            Language::En => Labels {
                file: "File",
                open: "Open…",
                open_recent: "Open Recent",
                no_recent_files: "No recent files",
                save_as: "Save As…",
                export_pdf: "Export PDF…",
                quit: "Quit RPT Designer",
                edit: "Edit",
                undo: "Undo",
                redo: "Redo",
                cut: "Cut",
                copy: "Copy",
                paste: "Paste",
                select_all: "Select All",
                deselect: "Deselect All",
                view: "View",
                design: "Design",
                preview: "Preview",
                zoom_in: "Zoom In",
                zoom_out: "Zoom Out",
                actual_size: "Actual Size",
                fit_width: "Fit Width",
                centimetres: "Centimetres",
                inches: "Inches",
                snap_to_grid: "Snap to Grid",
                field_explorer: "Field Explorer",
                properties: "Properties",
                language: "Language",
                format: "Format",
                align: "Align",
                lefts: "Lefts",
                centres: "Centres",
                rights: "Rights",
                tops: "Tops",
                middles: "Middles",
                bottoms: "Bottoms",
                edit_text: "Edit Text or Formula",
                section: "Section",
                move_up: "Move Up",
                move_down: "Move Down",
            },
            Language::Vi => Labels {
                file: "Tệp",
                open: "Mở…",
                open_recent: "Mở gần đây",
                no_recent_files: "Chưa có tệp gần đây",
                save_as: "Lưu thành…",
                export_pdf: "Xuất PDF…",
                quit: "Thoát RPT Designer",
                edit: "Sửa",
                undo: "Hoàn tác",
                redo: "Làm lại",
                cut: "Cắt",
                copy: "Sao chép",
                paste: "Dán",
                select_all: "Chọn tất cả",
                deselect: "Bỏ chọn tất cả",
                view: "Xem",
                design: "Thiết kế",
                preview: "Xem trước",
                zoom_in: "Phóng to",
                zoom_out: "Thu nhỏ",
                actual_size: "Kích thước thật",
                fit_width: "Vừa chiều ngang",
                centimetres: "Centimet",
                inches: "Inch",
                snap_to_grid: "Bám lưới",
                field_explorer: "Danh sách trường",
                properties: "Thuộc tính",
                language: "Ngôn ngữ",
                format: "Định dạng",
                align: "Căn",
                lefts: "Mép trái",
                centres: "Giữa ngang",
                rights: "Mép phải",
                tops: "Mép trên",
                middles: "Giữa dọc",
                bottoms: "Mép dưới",
                edit_text: "Sửa chữ hoặc công thức",
                section: "Vùng",
                move_up: "Chuyển lên",
                move_down: "Chuyển xuống",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::recent_label;

    #[test]
    fn recent_label_shows_name_then_folder() {
        assert_eq!(recent_label("/Users/a/reports/sales.rpt"), "sales.rpt — reports");
        assert_eq!(recent_label("C:\\data\\x.rpt"), "x.rpt — data");
        assert_eq!(recent_label("x.rpt"), "x.rpt");
    }
}
