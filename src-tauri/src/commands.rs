use crate::compile::{compile_exam as run_compile, pdf_data_url};
use crate::compose::{compose_exam as run_compose, parse_request, refresh_coverage, replace_item};
use crate::db::{default_library_root, Library};
use crate::embed::embed_approved;
use crate::export::export_exam as run_export;
use crate::images::{attach_data_urls, library_image_data_url};
use crate::ingest::{approve_question, extract_dir_for, run_import, save_edit, IngestContext};
use crate::keychain::{embedding_account, llm_account, mineru_account, OsKeychain, SecretStore};
use crate::qa::run_qa;
use crate::search::{attach_hit_images, search_bank as run_search, similar_questions as run_similar};
use crate::compile::engine_availability as read_engines;
use crate::menu::open_settings;
use crate::models::*;
use crate::onboarding::{
    check_connectivity, complete_onboarding as finish_onboarding, init_default_library,
    onboarding_state,
};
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
        init_default_library(&lib).map_err(|e| e.to_string())?;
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

fn attach_exam_images(lib: &Library, exam: &mut ExamRecord) {
    for item in &mut exam.items {
        attach_data_urls(lib, &mut item.question.images);
        if let Some(stim) = item.stimulus.as_mut() {
            attach_data_urls(lib, &mut stim.images);
        }
    }
}

#[tauri::command]
pub fn parse_exam_request(
    state: State<AppState>,
    request_text: String,
    blueprint: Option<ExamBlueprint>,
) -> Result<ExamBlueprint, String> {
    with_lib(&state, |lib| parse_request(lib, &request_text, blueprint))
}

#[tauri::command]
pub fn compose_exam(state: State<AppState>, request: ComposeRequest) -> Result<ExamRecord, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    let mut exam = run_compose(&lib, &state.secrets, &request).map_err(|e| e.to_string())?;
    attach_exam_images(&lib, &mut exam);
    Ok(exam)
}

#[tauri::command]
pub fn new_exam(state: State<AppState>, title: String) -> Result<ExamRecord, String> {
    with_lib(&state, |lib| {
        let id = lib.create_exam(&title, None, "mixed", Some(45), None, None)?;
        let mut exam = lib.load_exam(id)?;
        attach_exam_images(lib, &mut exam);
        Ok(exam)
    })
}

#[tauri::command]
pub fn get_exam(state: State<AppState>, exam_id: i64) -> Result<ExamRecord, String> {
    with_lib(&state, |lib| {
        let mut exam = lib.load_exam(exam_id)?;
        attach_exam_images(lib, &mut exam);
        Ok(exam)
    })
}

#[tauri::command]
pub fn list_exams(state: State<AppState>) -> Result<Vec<ExamRecord>, String> {
    with_lib(&state, |lib| {
        let mut exams = lib.list_exams()?;
        for exam in &mut exams {
            attach_exam_images(lib, exam);
        }
        Ok(exams)
    })
}

#[tauri::command]
pub fn reorder_exam_items(state: State<AppState>, request: ReorderRequest) -> Result<ExamRecord, String> {
    with_lib(&state, |lib| {
        lib.reorder_exam(request.exam_id, &request.question_ids)?;
        refresh_coverage(lib, request.exam_id)?;
        let mut exam = lib.load_exam(request.exam_id)?;
        attach_exam_images(lib, &mut exam);
        Ok(exam)
    })
}

#[tauri::command]
pub fn replace_exam_item(state: State<AppState>, request: ReplaceRequest) -> Result<ExamRecord, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    replace_item(
        &lib,
        &state.secrets,
        request.exam_id,
        request.question_id,
        request.harder,
    )
    .map_err(|e| e.to_string())?;
    refresh_coverage(&lib, request.exam_id).map_err(|e| e.to_string())?;
    let mut exam = lib.load_exam(request.exam_id).map_err(|e| e.to_string())?;
    attach_exam_images(&lib, &mut exam);
    Ok(exam)
}

#[tauri::command]
pub fn add_exam_item(state: State<AppState>, request: ExamItemEdit) -> Result<ExamRecord, String> {
    with_lib(&state, |lib| {
        lib.add_exam_question(request.exam_id, request.question_id, "Added from the bank.")?;
        refresh_coverage(lib, request.exam_id)?;
        let mut exam = lib.load_exam(request.exam_id)?;
        attach_exam_images(lib, &mut exam);
        Ok(exam)
    })
}

#[tauri::command]
pub fn remove_exam_item(state: State<AppState>, request: ExamItemEdit) -> Result<ExamRecord, String> {
    with_lib(&state, |lib| {
        lib.remove_exam_question(request.exam_id, request.question_id)?;
        refresh_coverage(lib, request.exam_id)?;
        let mut exam = lib.load_exam(request.exam_id)?;
        attach_exam_images(lib, &mut exam);
        Ok(exam)
    })
}

#[tauri::command]
pub fn qa_exam(state: State<AppState>, exam_id: i64) -> Result<QaReport, String> {
    with_lib(&state, |lib| {
        let exam = lib.load_exam(exam_id)?;
        run_qa(lib, &exam)
    })
}

#[tauri::command]
pub fn compile_exam(state: State<AppState>, exam_id: i64) -> Result<CompileOutcome, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    let mut outcome = run_compile(&lib, &state.secrets, exam_id).map_err(|e| e.to_string())?;
    attach_exam_images(&lib, &mut outcome.exam);
    Ok(outcome)
}

#[tauri::command]
pub fn export_exam(state: State<AppState>, exam_id: i64) -> Result<ExportOutcome, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    let mut outcome = run_export(&lib, &state.secrets, exam_id).map_err(|e| e.to_string())?;
    attach_exam_images(&lib, &mut outcome.exam);
    Ok(outcome)
}

#[tauri::command]
pub fn exam_pdf_data_url(
    state: State<AppState>,
    exam_id: i64,
    variant: String,
) -> Result<Option<String>, String> {
    with_lib(&state, |lib| pdf_data_url(lib, exam_id, &variant))
}

#[tauri::command]
pub fn exam_history(state: State<AppState>) -> Result<Vec<HistoryRow>, String> {
    with_lib(&state, |lib| lib.exam_history())
}

#[tauri::command]
pub fn load_mock_bank(state: State<AppState>) -> Result<usize, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    lib.put_setting("adapter_mode", "mock")
        .map_err(|e| e.to_string())?;
    let source = lib.root.join("mock-calc-bc-sample.pdf");
    std::fs::write(&source, b"%PDF-mock").map_err(|e| e.to_string())?;
    let ctx = IngestContext {
        lib: &lib,
        secrets: &state.secrets,
    };
    let import_id = run_import(&ctx, &source, |_| {}).map_err(|e| e.to_string())?;
    let items = lib
        .review_items_for_import(import_id)
        .map_err(|e| e.to_string())?;
    let mut approved = 0usize;
    for item in items {
        if approve_question(&lib, &state.secrets, item.question.id).is_ok() {
            approved += 1;
        }
    }
    embed_approved(&lib, &state.secrets).map_err(|e| e.to_string())?;
    Ok(approved)
}

#[tauri::command]
pub fn get_onboarding(state: State<AppState>) -> Result<OnboardingState, String> {
    with_lib(&state, |lib| onboarding_state(lib, &state.secrets))
}

#[tauri::command]
pub fn complete_onboarding(
    state: State<AppState>,
    use_mock: bool,
    template: String,
) -> Result<OnboardingState, String> {
    with_lib(&state, |lib| {
        finish_onboarding(lib, &state.secrets, use_mock, &template)
    })
}

#[tauri::command]
pub fn check_api_connectivity(state: State<AppState>) -> Result<OnboardingState, String> {
    with_lib(&state, |lib| check_connectivity(lib, &state.secrets))
}

#[tauri::command]
pub fn engine_availability() -> crate::compile::EngineAvailability {
    read_engines()
}
