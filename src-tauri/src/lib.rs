mod adapters;
mod commands;
mod compile;
mod compose;
mod db;
mod delete;
mod embed;
mod error;
mod exam_store;
mod export;
mod http;
mod images;
mod ingest;
mod keychain;
mod latex;
mod menu;
mod models;
mod onboarding;
mod qa;
mod search;
mod services;
mod settings;
mod tasks;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::open_default().map_err(|e| e.to_string())?;
            state.tasks.set_sink(std::sync::Arc::new(tasks::TauriSink {
                app: app.handle().clone(),
            }));
            app.manage(state);
            menu::install_menu(app.handle())?;
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_effects(
                    tauri::window::EffectsBuilder::new()
                        .effect(tauri::window::Effect::Sidebar)
                        .build(),
                );
            }
            if std::env::var("APFORGE_TASK_GALLERY").ok().as_deref() == Some("1") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.eval("window.location.replace('/?window=task-gallery')");
                }
            }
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
            commands::library_path,
            commands::parse_exam_request,
            commands::compose_exam,
            commands::get_exam,
            commands::list_exams,
            commands::reorder_exam_items,
            commands::replace_exam_item,
            commands::add_exam_item,
            commands::remove_exam_item,
            commands::qa_exam,
            commands::compile_exam,
            commands::export_exam,
            commands::exam_pdf_data_url,
            commands::exam_history,
            commands::load_mock_bank,
            commands::new_exam,
            commands::get_onboarding,
            commands::complete_onboarding,
            commands::check_api_connectivity,
            commands::engine_availability,
            commands::list_tasks,
            commands::cancel_task,
            commands::continue_wait,
            commands::start_compile,
            commands::compile_outcome,
            commands::start_import,
            commands::approve_clean_questions,
            commands::import_source_data_url,
            commands::start_compose,
            commands::start_export,
            commands::preview_delete_question,
            commands::delete_question,
            commands::preview_delete_import,
            commands::delete_import,
            commands::restore_deleted,
            commands::check_services,
            commands::fetch_remote_models,
            commands::test_service_connection,
            commands::start_reindex,
            commands::get_ui_state,
            commands::save_ui_state
        ])
        .run(tauri::generate_context!())
        .expect("error while running APForge");
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod qa_regression_tests;
