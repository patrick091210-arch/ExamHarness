mod adapters;
mod commands;
mod db;
mod embed;
mod error;
mod images;
mod ingest;
mod keychain;
mod menu;
mod models;
mod search;
mod settings;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::open_default().map_err(|e| e.to_string())?;
            app.manage(state);
            menu::install_menu(app.handle())?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            menu::handle_menu(app, event.id().as_ref());
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_subjects,
            commands::get_settings,
            commands::save_settings,
            commands::set_secret,
            commands::remove_secret,
            commands::import_file,
            commands::get_review_queue,
            commands::get_review_item,
            commands::save_question,
            commands::approve_review_question,
            commands::list_approved,
            commands::search_bank,
            commands::similar_questions,
            commands::embed_approved_questions,
            commands::bank_units,
            commands::embedding_models,
            commands::image_data_url,
            commands::open_settings_window,
            commands::library_path
        ])
        .run(tauri::generate_context!())
        .expect("error while running APForge");
}

#[cfg(test)]
mod tests;
