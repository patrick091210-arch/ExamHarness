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
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub lib: Mutex<Library>,
    pub secrets: OsKeychain,
    pub tasks: std::sync::Arc<crate::tasks::TaskRegistry>,
    pub library_root: PathBuf,
}

impl AppState {
    pub fn open_default() -> Result<Self, String> {
        let root = std::env::var("APFORGE_LIBRARY")
            .map(PathBuf::from)
            .unwrap_or_else(|_| default_library_root());
        let lib = Library::open(&root).map_err(|e| e.to_string())?;
        init_default_library(&lib).map_err(|e| e.to_string())?;
        // The sink is replaced with a Tauri emitter once the app handle exists.
        let tasks = std::sync::Arc::new(crate::tasks::TaskRegistry::new(std::sync::Arc::new(
            crate::tasks::VecSink::default(),
        )));
        Ok(Self {
            lib: Mutex::new(lib),
            secrets: OsKeychain,
            tasks,
            library_root: root,
        })
    }
}

fn with_lib<T>(state: &AppState, f: impl FnOnce(&Library) -> Result<T, crate::error::AppError>) -> Result<T, String> {
    let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
    f(&lib).map_err(|e| e.to_string())
}

async fn spawn_cmd<T, F>(app: AppHandle, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        f(&state)
    })
    .await
    .map_err(|e| format!("The background task failed: {e}"))?
}

fn load_settings_now(state: &AppState) -> Result<AppSettings, String> {
    with_lib(state, |lib| load_settings(lib, &state.secrets))
}

#[tauri::command]
pub async fn get_subjects(app: AppHandle) -> Result<Vec<Subject>, String> {
    spawn_cmd(app, |state| with_lib(state, |lib| lib.subjects())).await
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    spawn_cmd(app, load_settings_now).await
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: AppSettings) -> Result<AppSettings, String> {
    spawn_cmd(app, move |state| {
        {
            let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
            save_public_settings(&lib, &settings).map_err(|e| e.to_string())?;
        }
        load_settings_now(state)
    })
    .await
}

#[tauri::command]
pub async fn set_secret(app: AppHandle, name: String, secret: String) -> Result<AppSettings, String> {
    spawn_cmd(app, move |state| {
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
        load_settings_now(state)
    })
    .await
}

#[tauri::command]
pub async fn remove_secret(app: AppHandle, name: String) -> Result<AppSettings, String> {
    spawn_cmd(app, move |state| {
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
        load_settings_now(state)
    })
    .await
}

#[tauri::command]
pub async fn import_file(app: AppHandle, path: String) -> Result<i64, String> {
    let emit_handle = app.clone();
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        let ctx = IngestContext {
            lib: &lib,
            secrets: &state.secrets,
        };
        run_import(&ctx, PathBuf::from(path).as_path(), |progress| {
            let _ = emit_handle.emit("import-progress", progress);
        })
        .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn get_review_queue(app: AppHandle) -> Result<Vec<ImportQueue>, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| {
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
    })
    .await
}

#[tauri::command]
pub async fn get_review_item(app: AppHandle, question_id: i64) -> Result<ReviewItem, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            let mut item = lib.review_item(question_id)?;
            attach_data_urls(lib, &mut item.question.images);
            if let Some(stim) = item.stimulus.as_mut() {
                attach_data_urls(lib, &mut stim.images);
            }
            Ok(item)
        })
    })
    .await
}

#[tauri::command]
pub async fn save_question(app: AppHandle, edit: QuestionEdit) -> Result<ReviewItem, String> {
    spawn_cmd(app, move |state| {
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
    })
    .await
}

#[tauri::command]
pub async fn approve_review_question(app: AppHandle, question_id: i64) -> Result<ReviewItem, String> {
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        approve_question(&lib, &state.secrets, question_id).map_err(|e| e.to_string())?;
        let mut item = lib.review_item(question_id).map_err(|e| e.to_string())?;
        attach_data_urls(&lib, &mut item.question.images);
        Ok(item)
    })
    .await
}

#[tauri::command]
pub async fn approve_clean_questions(app: AppHandle, import_id: i64) -> Result<usize, String> {
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        let items = lib.review_items_for_import(import_id).map_err(|e| e.to_string())?;
        let mut approved = 0usize;
        for item in items {
            let q = &item.question;
            if q.status != "needs_review" {
                continue;
            }
            let clean = q.flags.is_empty()
                && !q.images.iter().any(|image| image.missing || image.low_resolution);
            if !clean {
                continue;
            }
            if approve_question(&lib, &state.secrets, q.id).is_ok() {
                approved += 1;
            }
        }
        Ok(approved)
    })
    .await
}

#[tauri::command]
pub async fn import_source_data_url(app: AppHandle, import_id: i64) -> Result<Option<String>, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            let dir = lib.root.join("imports").join(import_id.to_string());
            let Some(path) = std::fs::read_dir(&dir).ok().and_then(|entries| {
                entries.flatten().map(|e| e.path()).find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("original."))
                        .unwrap_or(false)
                })
            }) else {
                return Ok(None);
            };
            let bytes = std::fs::read(&path).map_err(|e| crate::error::AppError::msg(e.to_string()))?;
            if !bytes.starts_with(b"%PDF") {
                return Ok(None);
            }
            Ok(Some(format!(
                "data:application/pdf;base64,{}",
                base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
            )))
        })
    })
    .await
}

#[tauri::command]
pub async fn list_approved(app: AppHandle) -> Result<Vec<QuestionRecord>, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| {
            let mut items = lib.approved_questions()?;
            for item in &mut items {
                attach_data_urls(lib, &mut item.images);
            }
            Ok(items)
        })
    })
    .await
}

#[tauri::command]
pub async fn search_bank(app: AppHandle, query: BankSearchQuery) -> Result<Vec<SearchHit>, String> {
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        // D2: search reads the index built at import. It does not embed here.
        let mut hits = run_search(&lib, &state.secrets, &query).map_err(|e| e.to_string())?;
        attach_hit_images(&lib, &mut hits);
        Ok(hits)
    })
    .await
}

#[tauri::command]
pub async fn similar_questions(app: AppHandle, question_id: i64) -> Result<Vec<SearchHit>, String> {
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        let mut hits = run_similar(&lib, &state.secrets, question_id, 5).map_err(|e| e.to_string())?;
        attach_hit_images(&lib, &mut hits);
        Ok(hits)
    })
    .await
}

#[tauri::command]
pub async fn embed_approved_questions(app: AppHandle) -> Result<usize, String> {
    spawn_cmd(app, |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        embed_approved(&lib, &state.secrets).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn bank_units(app: AppHandle) -> Result<Vec<String>, String> {
    spawn_cmd(app, |state| with_lib(state, |lib| lib.distinct_units())).await
}

#[tauri::command]
pub async fn embedding_models(app: AppHandle) -> Result<Vec<EmbeddingModelInfo>, String> {
    spawn_cmd(app, |state| with_lib(state, |lib| lib.embedding_models())).await
}

#[tauri::command]
pub async fn image_data_url(app: AppHandle, image_id: i64) -> Result<Option<String>, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| library_image_data_url(lib, image_id))
    })
    .await
}

#[tauri::command]
pub fn open_settings_window(app: AppHandle) -> Result<(), String> {
    open_settings(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn library_path(app: AppHandle) -> Result<String, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| Ok(lib.root.to_string_lossy().to_string()))
    })
    .await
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
pub async fn parse_exam_request(
    app: AppHandle,
    request_text: String,
    blueprint: Option<ExamBlueprint>,
) -> Result<ExamBlueprint, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| parse_request(lib, &request_text, blueprint))
    })
    .await
}

#[tauri::command]
pub async fn compose_exam(app: AppHandle, request: ComposeRequest) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        let mut exam = run_compose(&lib, &state.secrets, &request).map_err(|e| e.to_string())?;
        attach_exam_images(&lib, &mut exam);
        Ok(exam)
    })
    .await
}

#[tauri::command]
pub async fn new_exam(app: AppHandle, title: String) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            let id = lib.create_exam(&title, None, "mixed", Some(45), None, None)?;
            let mut exam = lib.load_exam(id)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn get_exam(app: AppHandle, exam_id: i64) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            let mut exam = lib.load_exam(exam_id)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn list_exams(app: AppHandle) -> Result<Vec<ExamRecord>, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| {
            let mut exams = lib.list_exams()?;
            for exam in &mut exams {
                attach_exam_images(lib, exam);
            }
            Ok(exams)
        })
    })
    .await
}

#[tauri::command]
pub async fn reorder_exam_items(app: AppHandle, request: ReorderRequest) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            lib.reorder_exam(request.exam_id, &request.question_ids)?;
            refresh_coverage(lib, request.exam_id)?;
            let mut exam = lib.load_exam(request.exam_id)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn replace_exam_item(app: AppHandle, request: ReplaceRequest) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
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
    })
    .await
}

#[tauri::command]
pub async fn add_exam_item(app: AppHandle, request: ExamItemEdit) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            lib.add_exam_question(request.exam_id, request.question_id, "Added from the bank.")?;
            refresh_coverage(lib, request.exam_id)?;
            let mut exam = lib.load_exam(request.exam_id)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn remove_exam_item(app: AppHandle, request: ExamItemEdit) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            lib.remove_exam_question(request.exam_id, request.question_id)?;
            refresh_coverage(lib, request.exam_id)?;
            let mut exam = lib.load_exam(request.exam_id)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn qa_exam(app: AppHandle, exam_id: i64) -> Result<QaReport, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            let exam = lib.load_exam(exam_id)?;
            run_qa(lib, &exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn compile_exam(app: AppHandle, exam_id: i64) -> Result<CompileOutcome, String> {
    spawn_cmd(app, move |state| {
        // Independent connection: compiling must not freeze search or review (P01).
        let lib = Library::open(&state.library_root).map_err(|e| e.to_string())?;
        let mut outcome = run_compile(&lib, &state.secrets, exam_id).map_err(|e| e.to_string())?;
        attach_exam_images(&lib, &mut outcome.exam);
        Ok(outcome)
    })
    .await
}

#[tauri::command]
pub async fn compile_outcome(app: AppHandle, exam_id: i64) -> Result<CompileOutcome, String> {
    spawn_cmd(app, move |state| {
        let lib = Library::open(&state.library_root).map_err(|e| e.to_string())?;
        let mut outcome = crate::compile::latest_compile_outcome(&lib, exam_id).map_err(|e| e.to_string())?;
        attach_exam_images(&lib, &mut outcome.exam);
        Ok(outcome)
    })
    .await
}

#[tauri::command]
pub fn start_compile(app: AppHandle, exam_id: i64) -> crate::tasks::TaskHandle {
    spawn_task(&app, "cpl", crate::tasks::TaskType::ExamCompose, move |root, secrets, registry, id| {
        crate::tasks::compose_task::run_compile_task(root, secrets, exam_id, registry, id);
    })
}

#[tauri::command]
pub async fn export_exam(app: AppHandle, exam_id: i64) -> Result<ExportOutcome, String> {
    spawn_cmd(app, move |state| {
        let lib = state.lib.lock().map_err(|_| "Library is busy.".to_string())?;
        let mut outcome = run_export(&lib, &state.secrets, exam_id).map_err(|e| e.to_string())?;
        attach_exam_images(&lib, &mut outcome.exam);
        Ok(outcome)
    })
    .await
}

#[tauri::command]
pub async fn exam_pdf_data_url(
    app: AppHandle,
    exam_id: i64,
    variant: String,
) -> Result<Option<String>, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| pdf_data_url(lib, exam_id, &variant))
    })
    .await
}

#[tauri::command]
pub async fn exam_history(app: AppHandle) -> Result<Vec<HistoryRow>, String> {
    spawn_cmd(app, |state| with_lib(state, |lib| lib.exam_history())).await
}

#[tauri::command]
pub async fn load_mock_bank(app: AppHandle) -> Result<usize, String> {
    spawn_cmd(app, |state| {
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
    })
    .await
}

#[tauri::command]
pub async fn get_onboarding(app: AppHandle) -> Result<OnboardingState, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| onboarding_state(lib, &state.secrets))
    })
    .await
}

#[tauri::command]
pub async fn complete_onboarding(
    app: AppHandle,
    use_mock: bool,
    template: String,
) -> Result<OnboardingState, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            finish_onboarding(lib, &state.secrets, use_mock, &template)
        })
    })
    .await
}

#[tauri::command]
pub async fn check_api_connectivity(app: AppHandle) -> Result<OnboardingState, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| check_connectivity(lib, &state.secrets))
    })
    .await
}

#[tauri::command]
pub fn engine_availability() -> crate::compile::EngineAvailability {
    read_engines()
}

#[tauri::command]
pub async fn check_services(app: AppHandle) -> Result<Vec<crate::services::ServiceLight>, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| crate::services::check_services(lib, &state.secrets))
    })
    .await
}

#[tauri::command]
pub fn list_tasks(app: AppHandle) -> Vec<crate::tasks::TaskSnapshot> {
    app.state::<AppState>().tasks.list()
}

#[tauri::command]
pub fn cancel_task(app: AppHandle, task_id: String) -> bool {
    app.state::<AppState>().tasks.cancel(&task_id)
}

#[tauri::command]
pub fn continue_wait(app: AppHandle, task_id: String) -> bool {
    app.state::<AppState>().tasks.request_wait_more(&task_id)
}

#[tauri::command]
pub fn start_import(app: AppHandle, path: String, force: Option<bool>) -> Result<crate::tasks::TaskHandle, String> {
    let state = app.state::<AppState>();
    // D5: one import at a time. A second request is rejected rather than queued
    // silently; the UI shows the running import.
    let busy = state.tasks.list().iter().any(|snap| {
        snap.latest.task_type == crate::tasks::TaskType::ImportParse
            && !snap.latest.status.is_terminal()
    });
    if busy {
        return Err("An import is already running.".into());
    }
    let task_id = crate::tasks::new_task_id("imp");
    state.tasks.register(&task_id);
    let root = state.library_root.clone();
    let registry = state.tasks.clone();
    let secrets: std::sync::Arc<dyn crate::keychain::SecretStore> =
        std::sync::Arc::new(crate::keychain::OsKeychain);
    let task_id_clone = task_id.clone();
    std::thread::spawn(move || {
        crate::tasks::import_task::run_import_task_with(
            root,
            secrets,
            PathBuf::from(path),
            registry,
            task_id_clone,
            force.unwrap_or(false),
        );
    });
    Ok(crate::tasks::TaskHandle {
        task_id,
        task_type: crate::tasks::TaskType::ImportParse,
    })
}

fn spawn_task(
    app: &AppHandle,
    prefix: &str,
    task_type: crate::tasks::TaskType,
    work: impl FnOnce(PathBuf, std::sync::Arc<dyn crate::keychain::SecretStore>, std::sync::Arc<crate::tasks::TaskRegistry>, String)
        + Send
        + 'static,
) -> crate::tasks::TaskHandle {
    let state = app.state::<AppState>();
    let task_id = crate::tasks::new_task_id(prefix);
    state.tasks.register(&task_id);
    let root = state.library_root.clone();
    let registry = state.tasks.clone();
    let secrets: std::sync::Arc<dyn crate::keychain::SecretStore> =
        std::sync::Arc::new(crate::keychain::OsKeychain);
    let id = task_id.clone();
    std::thread::spawn(move || work(root, secrets, registry, id));
    crate::tasks::TaskHandle { task_id, task_type }
}

#[tauri::command]
pub fn start_compose(app: AppHandle, request: ComposeRequest) -> crate::tasks::TaskHandle {
    spawn_task(&app, "cmp", crate::tasks::TaskType::ExamCompose, move |root, secrets, registry, id| {
        crate::tasks::compose_task::run_compose_task(root, secrets, request, registry, id);
    })
}

#[tauri::command]
pub fn start_export(
    app: AppHandle,
    exam_id: i64,
    dest_dir: Option<String>,
) -> crate::tasks::TaskHandle {
    spawn_task(&app, "exp", crate::tasks::TaskType::PdfExport, move |root, secrets, registry, id| {
        crate::tasks::compose_task::run_export_task(
            root,
            secrets,
            exam_id,
            dest_dir.map(PathBuf::from),
            registry,
            id,
        );
    })
}

#[tauri::command]
pub fn preview_delete_question(app: AppHandle, question_id: i64) -> Result<crate::delete::DeletePreview, String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| crate::delete::preview_question(lib, question_id))
}

#[tauri::command]
pub fn delete_question(
    app: AppHandle,
    question_id: i64,
    force: bool,
) -> Result<crate::delete::DeleteUndo, String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| crate::delete::delete_question(lib, question_id, force))
}

#[tauri::command]
pub fn preview_delete_import(app: AppHandle, import_id: i64) -> Result<crate::delete::DeletePreview, String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| crate::delete::preview_import(lib, import_id))
}

#[tauri::command]
pub fn delete_import(app: AppHandle, import_id: i64, force: bool) -> Result<crate::delete::DeleteUndo, String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| crate::delete::delete_import(lib, import_id, force))
}

#[tauri::command]
pub fn restore_deleted(app: AppHandle, undo: crate::delete::DeleteUndo) -> Result<(), String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| crate::delete::restore(lib, &undo))
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub workspace: String,
    pub exam_id: Option<i64>,
}

#[tauri::command]
pub fn get_ui_state(app: AppHandle) -> Result<UiState, String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| {
        Ok(UiState {
            workspace: lib
                .get_setting("last_workspace")?
                .unwrap_or_else(|| "import".into()),
            exam_id: lib
                .get_setting("last_exam_id")?
                .and_then(|v| v.parse().ok()),
        })
    })
}

#[tauri::command]
pub fn save_ui_state(app: AppHandle, workspace: String, exam_id: Option<i64>) -> Result<(), String> {
    let state = app.state::<AppState>();
    with_lib(&state, |lib| {
        lib.put_setting("last_workspace", &workspace)?;
        match exam_id {
            Some(id) => lib.put_setting("last_exam_id", &id.to_string())?,
            None => lib.put_setting("last_exam_id", "")?,
        }
        Ok(())
    })
}
