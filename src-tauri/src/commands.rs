use crate::compile::{compile_exam as run_compile, pdf_data_url};
use crate::compose::{compose_exam as run_compose, parse_request, refresh_coverage, replace_item};
use crate::db::{default_library_root, Library};
use crate::embed::embed_approved;
use crate::export::export_exam as run_export;
use crate::images::{attach_data_urls, attach_data_urls_from_root, library_image_data_url};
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

/// Opens a short-lived independent SQLite connection (WAL + busy_timeout) so
/// commands that call remote APIs, Keychain, or TeX compilers never block the
/// shared `AppState.lib` mutex used by quick UI queries.
fn with_detached_lib<T>(
    state: &AppState,
    f: impl FnOnce(&Library) -> Result<T, crate::error::AppError>,
) -> Result<T, String> {
    let lib = Library::open(&state.library_root).map_err(|e| e.to_string())?;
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
        with_detached_lib(state, |lib| {
            let ctx = IngestContext {
                lib,
                secrets: &state.secrets,
            };
            run_import(&ctx, PathBuf::from(path).as_path(), |progress| {
                let _ = emit_handle.emit("import-progress", progress);
            })
        })
    })
    .await
}

#[tauri::command]
pub async fn get_review_queue(app: AppHandle) -> Result<Vec<ImportQueue>, String> {
    spawn_cmd(app, |state| {
        let mut queue = with_lib(state, |lib| lib.review_queue())?;
        for import in &mut queue {
            for item in &mut import.items {
                attach_data_urls_from_root(&state.library_root, &mut item.question.images);
                if let Some(stim) = item.stimulus.as_mut() {
                    attach_data_urls_from_root(&state.library_root, &mut stim.images);
                }
            }
        }
        Ok(queue)
    })
    .await
}

#[tauri::command]
pub async fn get_review_item(app: AppHandle, question_id: i64) -> Result<ReviewItem, String> {
    spawn_cmd(app, move |state| {
        let mut item = with_lib(state, |lib| lib.review_item(question_id))?;
        attach_data_urls_from_root(&state.library_root, &mut item.question.images);
        if let Some(stim) = item.stimulus.as_mut() {
            attach_data_urls_from_root(&state.library_root, &mut stim.images);
        }
        Ok(item)
    })
    .await
}

#[tauri::command]
pub async fn save_question(app: AppHandle, edit: QuestionEdit) -> Result<ReviewItem, String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            let current = lib.load_question(edit.id)?;
            let extract = current.import_id.map(|id| extract_dir_for(lib, id));
            save_edit(lib, &edit, extract.as_deref())?;
            if current.status == "approved" {
                crate::embed::embed_question(lib, &state.secrets, edit.id)?;
            }
            let mut item = lib.review_item(edit.id)?;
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
pub async fn approve_review_question(app: AppHandle, question_id: i64) -> Result<ReviewItem, String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            approve_question(lib, &state.secrets, question_id)?;
            let mut item = lib.review_item(question_id)?;
            attach_data_urls(lib, &mut item.question.images);
            Ok(item)
        })
    })
    .await
}

#[tauri::command]
pub async fn approve_clean_questions(app: AppHandle, import_id: i64) -> Result<usize, String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            let items = lib.review_items_for_import(import_id)?;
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
                if approve_question(lib, &state.secrets, q.id).is_ok() {
                    approved += 1;
                }
            }
            Ok(approved)
        })
    })
    .await
}

#[tauri::command]
pub async fn import_source_data_url(app: AppHandle, import_id: i64) -> Result<Option<String>, String> {
    spawn_cmd(app, move |state| {
        let dir = state.library_root.join("imports").join(import_id.to_string());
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
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        if !bytes.starts_with(b"%PDF") {
            return Ok(None);
        }
        Ok(Some(format!(
            "data:application/pdf;base64,{}",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
        )))
    })
    .await
}

#[tauri::command]
pub async fn list_approved(app: AppHandle) -> Result<Vec<QuestionRecord>, String> {
    spawn_cmd(app, |state| {
        let mut items = with_lib(state, |lib| lib.approved_questions())?;
        for item in &mut items {
            attach_data_urls_from_root(&state.library_root, &mut item.images);
        }
        Ok(items)
    })
    .await
}

#[tauri::command]
pub async fn search_bank(app: AppHandle, query: BankSearchQuery) -> Result<Vec<SearchHit>, String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            // D2: search reads the index built at import. It does not embed here.
            let mut hits = run_search(lib, &state.secrets, &query)?;
            attach_hit_images(lib, &mut hits);
            Ok(hits)
        })
    })
    .await
}

#[tauri::command]
pub async fn similar_questions(app: AppHandle, question_id: i64) -> Result<Vec<SearchHit>, String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            let mut hits = run_similar(lib, &state.secrets, question_id, 5)?;
            attach_hit_images(lib, &mut hits);
            Ok(hits)
        })
    })
    .await
}

#[tauri::command]
pub async fn embed_approved_questions(app: AppHandle) -> Result<usize, String> {
    spawn_cmd(app, |state| {
        with_detached_lib(state, |lib| embed_approved(lib, &state.secrets))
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
    attach_exam_images_from_root(&lib.root, exam);
}

fn attach_exam_images_from_root(root: &std::path::Path, exam: &mut ExamRecord) {
    for item in &mut exam.items {
        attach_data_urls_from_root(root, &mut item.question.images);
        if let Some(stim) = item.stimulus.as_mut() {
            attach_data_urls_from_root(root, &mut stim.images);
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
        with_detached_lib(state, |lib| {
            let mut exam = run_compose(lib, &state.secrets, &request)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn new_exam(app: AppHandle, title: String) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        let mut exam = with_lib(state, |lib| {
            let id = lib.create_exam(&title, None, "mixed", Some(45), None, None)?;
            lib.load_exam(id)
        })?;
        attach_exam_images_from_root(&state.library_root, &mut exam);
        Ok(exam)
    })
    .await
}

#[tauri::command]
pub async fn get_exam(app: AppHandle, exam_id: i64) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        let mut exam = with_lib(state, |lib| lib.load_exam(exam_id))?;
        attach_exam_images_from_root(&state.library_root, &mut exam);
        Ok(exam)
    })
    .await
}

#[tauri::command]
pub async fn list_exams(app: AppHandle) -> Result<Vec<ExamRecord>, String> {
    spawn_cmd(app, |state| {
        let mut exams = with_lib(state, |lib| lib.list_exams())?;
        for exam in &mut exams {
            attach_exam_images_from_root(&state.library_root, exam);
        }
        Ok(exams)
    })
    .await
}

#[tauri::command]
pub async fn reorder_exam_items(app: AppHandle, request: ReorderRequest) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        let mut exam = with_lib(state, |lib| {
            lib.reorder_exam(request.exam_id, &request.question_ids)?;
            refresh_coverage(lib, request.exam_id)?;
            lib.load_exam(request.exam_id)
        })?;
        attach_exam_images_from_root(&state.library_root, &mut exam);
        Ok(exam)
    })
    .await
}

#[tauri::command]
pub async fn replace_exam_item(app: AppHandle, request: ReplaceRequest) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            replace_item(
                lib,
                &state.secrets,
                request.exam_id,
                request.question_id,
                request.harder,
            )?;
            refresh_coverage(lib, request.exam_id)?;
            let mut exam = lib.load_exam(request.exam_id)?;
            attach_exam_images(lib, &mut exam);
            Ok(exam)
        })
    })
    .await
}

#[tauri::command]
pub async fn add_exam_item(app: AppHandle, request: ExamItemEdit) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        let mut exam = with_lib(state, |lib| {
            lib.add_exam_question(request.exam_id, request.question_id, "从题库加入。")?;
            refresh_coverage(lib, request.exam_id)?;
            lib.load_exam(request.exam_id)
        })?;
        attach_exam_images_from_root(&state.library_root, &mut exam);
        Ok(exam)
    })
    .await
}

#[tauri::command]
pub async fn remove_exam_item(app: AppHandle, request: ExamItemEdit) -> Result<ExamRecord, String> {
    spawn_cmd(app, move |state| {
        let mut exam = with_lib(state, |lib| {
            lib.remove_exam_question(request.exam_id, request.question_id)?;
            refresh_coverage(lib, request.exam_id)?;
            lib.load_exam(request.exam_id)
        })?;
        attach_exam_images_from_root(&state.library_root, &mut exam);
        Ok(exam)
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
        with_detached_lib(state, |lib| {
            let mut outcome = run_export(lib, &state.secrets, exam_id)?;
            attach_exam_images(lib, &mut outcome.exam);
            Ok(outcome)
        })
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
        with_detached_lib(state, |lib| pdf_data_url(lib, exam_id, &variant))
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
        with_detached_lib(state, |lib| {
            lib.put_setting("adapter_mode", "mock")?;
            let source = lib.root.join("mock-calc-bc-sample.pdf");
            std::fs::write(&source, b"%PDF-mock")?;
            let ctx = IngestContext {
                lib,
                secrets: &state.secrets,
            };
            let import_id = run_import(&ctx, &source, |_| {})?;
            let items = lib.review_items_for_import(import_id)?;
            let mut approved = 0usize;
            for item in items {
                if approve_question(lib, &state.secrets, item.question.id).is_ok() {
                    approved += 1;
                }
            }
            embed_approved(lib, &state.secrets)?;
            Ok(approved)
        })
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
        with_detached_lib(state, |lib| check_connectivity(lib, &state.secrets))
    })
    .await
}

#[tauri::command]
pub async fn engine_availability() -> Result<crate::compile::EngineAvailability, String> {
    tauri::async_runtime::spawn_blocking(read_engines)
        .await
        .map_err(|e| format!("The background task failed: {e}"))
}

#[tauri::command]
pub async fn check_services(app: AppHandle) -> Result<Vec<crate::services::ServiceLight>, String> {
    spawn_cmd(app, |state| {
        // Short lock to snapshot settings/keys, then probe concurrently without holding any lock.
        let config = with_lib(state, |lib| {
            crate::services::load_probe_config(lib, &state.secrets)
        })?;
        Ok(crate::services::check_services_with_config(&config))
    })
    .await
}

#[tauri::command]
pub async fn fetch_remote_models(
    app: AppHandle,
    endpoint: String,
    secret_name: Option<String>,
    api_key: Option<String>,
) -> Result<Vec<crate::services::RemoteModelInfo>, String> {
    spawn_cmd(app, move |state| {
        let resolved_key = if let Some(explicit) = api_key.filter(|k| !k.trim().is_empty()) {
            Some(explicit)
        } else if let Some(name) = secret_name.as_deref() {
            let account = match name {
                "mineru_api" => Some(mineru_account()),
                "llm_api" => Some(llm_account()),
                "embedding_api" => Some(embedding_account()),
                _ => None,
            };
            account
                .and_then(|acc| state.secrets.get_secret(acc).ok().flatten())
        } else {
            None
        };
        crate::services::fetch_remote_models(&endpoint, resolved_key.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn test_service_connection(
    app: AppHandle,
    request: crate::services::ServiceTestRequest,
) -> Result<crate::services::ServiceTestResult, String> {
    spawn_cmd(app, move |state| {
        let resolved_key = if let Some(explicit) = request
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            Some(explicit.to_string())
        } else {
            let account = match request.service.as_str() {
                "mineru" => Some(mineru_account()),
                "llm" => Some(llm_account()),
                "embedding" => Some(embedding_account()),
                _ => None,
            };
            let direct = account.and_then(|acc| state.secrets.get_secret(acc).ok().flatten());
            if direct.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                direct
            } else if request.service == "embedding" {
                let llm_ep = with_lib(state, |lib| lib.get_setting("llm_endpoint")).ok().flatten().unwrap_or_default();
                let same = !llm_ep.trim().is_empty()
                    && request
                        .endpoint
                        .trim()
                        .trim_end_matches('/')
                        .eq_ignore_ascii_case(llm_ep.trim().trim_end_matches('/'));
                if same {
                    state.secrets.get_secret(llm_account()).ok().flatten()
                } else {
                    None
                }
            } else {
                None
            }
        };
        Ok(crate::services::test_single_service(
            &request,
            resolved_key.as_deref(),
        ))
    })
    .await
}

#[tauri::command]
pub fn start_reindex(app: AppHandle) -> crate::tasks::TaskHandle {
    spawn_task(
        &app,
        "idx",
        crate::tasks::TaskType::IndexEmbed,
        move |root, secrets, registry, id| {
            crate::tasks::reindex_task::run_reindex_task(root, secrets, registry, id);
        },
    )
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
    state
        .tasks
        .register_pending(&task_id, crate::tasks::TaskType::ImportParse, 6);
    let root = state.library_root.clone();
    let registry = state.tasks.clone();
    let secrets: std::sync::Arc<dyn crate::keychain::SecretStore> =
        std::sync::Arc::new(crate::keychain::OsKeychain);
    let task_id_clone = task_id.clone();
    std::thread::spawn(move || {
        let reg_guard = registry.clone();
        let id_guard = task_id_clone.clone();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            crate::tasks::import_task::run_import_task_with(
                root,
                secrets,
                PathBuf::from(path),
                registry,
                task_id_clone,
                force.unwrap_or(false),
            );
        }));
        if outcome.is_err() {
            reg_guard.ensure_terminal_on_exit(
                &id_guard,
                crate::tasks::TaskType::ImportParse,
                "The import worker stopped unexpectedly.",
            );
        }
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
    let stages = match task_type {
        crate::tasks::TaskType::PdfExport => 3,
        crate::tasks::TaskType::IndexEmbed => 3,
        _ => 6,
    };
    state.tasks.register_pending(&task_id, task_type, stages);
    let root = state.library_root.clone();
    let registry = state.tasks.clone();
    let secrets: std::sync::Arc<dyn crate::keychain::SecretStore> =
        std::sync::Arc::new(crate::keychain::OsKeychain);
    let id = task_id.clone();
    std::thread::spawn(move || {
        let reg_guard = registry.clone();
        let id_guard = id.clone();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            work(root, secrets, registry, id);
        }));
        if outcome.is_err() {
            reg_guard.ensure_terminal_on_exit(
                &id_guard,
                task_type,
                "The background worker stopped unexpectedly.",
            );
        }
    });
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
pub async fn preview_delete_question(
    app: AppHandle,
    question_id: i64,
) -> Result<crate::delete::DeletePreview, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| crate::delete::preview_question(lib, question_id))
    })
    .await
}

#[tauri::command]
pub async fn delete_question(
    app: AppHandle,
    question_id: i64,
    force: bool,
) -> Result<crate::delete::DeleteUndo, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| crate::delete::delete_question(lib, question_id, force))
    })
    .await
}

#[tauri::command]
pub async fn preview_delete_import(
    app: AppHandle,
    import_id: i64,
) -> Result<crate::delete::DeletePreview, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| crate::delete::preview_import(lib, import_id))
    })
    .await
}

#[tauri::command]
pub async fn delete_import(
    app: AppHandle,
    import_id: i64,
    force: bool,
) -> Result<crate::delete::DeleteUndo, String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| crate::delete::delete_import(lib, import_id, force))
    })
    .await
}

#[tauri::command]
pub async fn restore_deleted(app: AppHandle, undo: crate::delete::DeleteUndo) -> Result<(), String> {
    spawn_cmd(app, move |state| {
        with_detached_lib(state, |lib| {
            crate::delete::restore_with_embeddings(lib, &state.secrets, &undo)
        })
    })
    .await
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub workspace: String,
    pub exam_id: Option<i64>,
}

#[tauri::command]
pub async fn get_ui_state(app: AppHandle) -> Result<UiState, String> {
    spawn_cmd(app, |state| {
        with_lib(state, |lib| {
            Ok(UiState {
                workspace: lib
                    .get_setting("last_workspace")?
                    .unwrap_or_else(|| "import".into()),
                exam_id: lib
                    .get_setting("last_exam_id")?
                    .and_then(|v| v.parse().ok()),
            })
        })
    })
    .await
}

#[tauri::command]
pub async fn save_ui_state(
    app: AppHandle,
    workspace: String,
    exam_id: Option<i64>,
) -> Result<(), String> {
    spawn_cmd(app, move |state| {
        with_lib(state, |lib| {
            lib.put_setting("last_workspace", &workspace)?;
            match exam_id {
                Some(id) => lib.put_setting("last_exam_id", &id.to_string())?,
                None => lib.put_setting("last_exam_id", "")?,
            }
            Ok(())
        })
    })
    .await
}
