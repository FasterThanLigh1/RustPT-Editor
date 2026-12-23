//! Crystal Reports designer: report logic behind the Tauri commands.

pub mod commands;
pub mod dataset_xml;
pub mod design_model;
pub mod fonts;
pub mod formula_check;
pub mod menu;
pub mod parameters;
pub mod preview;
pub mod settings;
pub mod xml_data;
#[cfg(test)]
mod test_support;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::Manager;

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings_path = app.path().app_data_dir()?.join("settings.json");
            app.manage(commands::AppState(std::sync::Mutex::new(commands::ViewerState::new(settings_path))));
            let menu_state = commands::initial_menu_state(app.state());
            menu::install(app.handle(), &menu_state)?;
            menu::forward_events(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_settings,
            commands::set_ruler_unit,
            commands::set_snap,
            commands::remove_recent_file,
            commands::set_language,
            commands::set_menu,
            commands::open_report,
            commands::design_model,
            commands::parameter_form,
            commands::set_xml_path,
            commands::render_preview,
            commands::preview_page,
            commands::export_pdf,
            commands::move_objects,
            commands::resize_object,
            commands::set_text_run,
            commands::set_formula,
            commands::resize_section,
            commands::move_section,
            commands::shift_section,
            commands::add_line,
            commands::delete_line,
            commands::set_line_spacing,
            commands::undo,
            commands::redo,
            commands::check_formula,
            commands::save_as,
        ])
        .run(tauri::generate_context!())
        .expect("error while running RPT Designer");
}
