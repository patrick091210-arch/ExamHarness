use crate::db::{default_library_root, Library};
use crate::embed::embed_approved;
use crate::images::{attach_data_urls, library_image_data_url};
use crate::ingest::{approve_question, extract_dir_for, run_import, save_edit, IngestContext};
use crate::keychain::{embedding_account, llm_account, mineru_account, OsKeychain, SecretStore};
use crate::search::{attach_hit_images, search_bank as run_search, similar_questions as run_similar};
use crate::menu::open_settings;
use crate::models::*;
use crate::settings::{load_settings, save_public_settings};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

pub struct AppState {
    pub lib: Mutex<Library>,
    pub secrets: OsKeychain,
}

impl AppState {
    pub fn open_default() -> Result<Self, String> {
        let root = std::env::var("APFORGE_LIBRARY")
            .map(PathBuf::from)
            .unwrap_or_else(|_| default_library_root());
        let lib = Library::open(root).map_err(|e| e.to_string())?;
        Ok(Self {
            lib: Mutex::new(lib),
            secrets: OsKeychain,
        })
    }
}

fn with_lib<T>(state: &AppState, f: impl FnOnce(&Library) -> Result<T, crate::error::AppError>) -> Result<T, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    f(&lib).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_subjects(state: State<AppState>) -> Result<Vec<Subject>, String> {
    with_lib(&state, |lib| lib.subjects())
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Result<AppSettings, String> {
    with_lib(&state, |lib| load_settings(lib, &state.secrets))
}

#[tauri::command]
pub fn save_settings(state: State<AppState>, settings: AppSettings) -> Result<AppSettings, String> {
    {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        save_public_settings(&lib, &settings).map_err(|e| e.to_string())?;
    }
    get_settings(state)
}

#[tauri::command]
pub fn set_secret(state: State<AppState>, name: String, secret: String) -> Result<AppSettings, String> {
    let account = match name.as_str() {
        "mineru_api" => mineru_account(),
        "llm_api" => llm_account(),
        "embedding_api" => embedding_account(),
        _ => return Err("Unknown secret name.".into()),
    };
    if secret.trim().is_empty() {
        return Err("Enter a key before saving.".into());
    }
    state
        .secrets
        .set_secret(account, secret.trim())
        .map_err(|e| e.to_string())?;
    {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        lib.upsert_secret_ref(&name, account)
            .map_err(|e| e.to_string())?;
    }
    get_settings(state)
}

#[tauri::command]
pub fn remove_secret(state: State<AppState>, name: String) -> Result<AppSettings, String> {
    let account = match name.as_str() {
        "mineru_api" => mineru_account(),
        "llm_api" => llm_account(),
        "embedding_api" => embedding_account(),
        _ => return Err("Unknown secret name.".into()),
    };
    state
        .secrets
        .delete_secret(account)
        .map_err(|e| e.to_string())?;
    {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        lib.delete_secret_ref(&name).map_err(|e| e.to_string())?;
    }
    get_settings(state)
}

#[tauri::command]
pub fn import_file(app: AppHandle, state: State<AppState>, path: String) -> Result<i64, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    let ctx = IngestContext {
        lib: &lib,
        secrets: &state.secrets,
    };
    run_import(&ctx, PathBuf::from(path).as_path(), |progress| {
        let _ = app.emit("import-progress", progress);
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_review_queue(state: State<AppState>) -> Result<Vec<ImportQueue>, String> {
    with_lib(&state, |lib| {
        let mut queue = lib.review_queue()?;
        for import in &mut queue {
            for item in &mut import.items {
                attach_data_urls(lib, &mut item.question.images);
                if let Some(stim) = item.stimulus.as_mut() {
                    attach_data_urls(lib, &mut stim.images);
                }
            }
        }
        Ok(queue)
    })
}

#[tauri::command]
pub fn get_review_item(state: State<AppState>, question_id: i64) -> Result<ReviewItem, String> {
    with_lib(&state, |lib| {
        let mut item = lib.review_item(question_id)?;
        attach_data_urls(lib, &mut item.question.images);
        if let Some(stim) = item.stimulus.as_mut() {
            attach_data_urls(lib, &mut stim.images);
        }
        Ok(item)
    })
}

#[tauri::command]
pub fn save_question(state: State<AppState>, edit: QuestionEdit) -> Result<ReviewItem, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    let current = lib.load_question(edit.id).map_err(|e| e.to_string())?;
    let extract = current.import_id.map(|id| extract_dir_for(&lib, id));
    save_edit(&lib, &edit, extract.as_deref()).map_err(|e| e.to_string())?;
    if current.status == "approved" {
        crate::embed::embed_question(&lib, &state.secrets, edit.id).map_err(|e| e.to_string())?;
    }
    let mut item = lib.review_item(edit.id).map_err(|e| e.to_string())?;
    attach_data_urls(&lib, &mut item.question.images);
    if let Some(stim) = item.stimulus.as_mut() {
        attach_data_urls(&lib, &mut stim.images);
    }
    Ok(item)
}

#[tauri::command]
pub fn approve_review_question(state: State<AppState>, question_id: i64) -> Result<ReviewItem, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    approve_question(&lib, &state.secrets, question_id).map_err(|e| e.to_string())?;
    let mut item = lib.review_item(question_id).map_err(|e| e.to_string())?;
    attach_data_urls(&lib, &mut item.question.images);
    Ok(item)
}

#[tauri::command]
pub fn list_approved(state: State<AppState>) -> Result<Vec<QuestionRecord>, String> {
    with_lib(&state, |lib| {
        let mut items = lib.approved_questions()?;
        for item in &mut items {
            attach_data_urls(lib, &mut item.images);
        }
        Ok(items)
    })
}

#[tauri::command]
pub fn search_bank(state: State<AppState>, query: BankSearchQuery) -> Result<Vec<SearchHit>, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    embed_approved(&lib, &state.secrets).map_err(|e| e.to_string())?;
    let mut hits = run_search(&lib, &state.secrets, &query).map_err(|e| e.to_string())?;
    attach_hit_images(&lib, &mut hits);
    Ok(hits)
}

#[tauri::command]
pub fn similar_questions(state: State<AppState>, question_id: i64) -> Result<Vec<SearchHit>, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    let mut hits = run_similar(&lib, &state.secrets, question_id, 5).map_err(|e| e.to_string())?;
    attach_hit_images(&lib, &mut hits);
    Ok(hits)
}

#[tauri::command]
pub fn embed_approved_questions(state: State<AppState>) -> Result<usize, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    embed_approved(&lib, &state.secrets).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn bank_units(state: State<AppState>) -> Result<Vec<String>, String> {
    with_lib(&state, |lib| lib.distinct_units())
}

#[tauri::command]
pub fn embedding_models(state: State<AppState>) -> Result<Vec<EmbeddingModelInfo>, String> {
    with_lib(&state, |lib| lib.embedding_models())
}

#[tauri::command]
pub fn image_data_url(state: State<AppState>, image_id: i64) -> Result<Option<String>, String> {
    with_lib(&state, |lib| library_image_data_url(lib, image_id))
}

#[tauri::command]
pub fn open_settings_window(app: AppHandle) -> Result<(), String> {
    open_settings(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn library_path(state: State<AppState>) -> Result<String, String> {
    with_lib(&state, |lib| Ok(lib.root.to_string_lossy().to_string()))
}
