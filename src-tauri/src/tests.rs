use crate::adapters::mineru::{extract_zip_bytes, parse_cloud_v4};
use crate::db::{reject_secret_key, Library};
use crate::images::{collect_image_refs, persist_question_images};
use crate::ingest::{approve_question, run_import, save_edit, IngestContext};
use crate::keychain::{mineru_account, MemoryKeychain, SecretStore};
use crate::models::QuestionEdit;
use crate::settings::load_settings;
use std::fs;
use std::io::Write;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn open_temp_lib() -> (tempfile::TempDir, Library, MemoryKeychain) {
    let dir = tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    (dir, lib, MemoryKeychain::default())
}

#[test]
fn settings_reject_secret_keys() {
    assert!(reject_secret_key("mineru_api_key").is_err());
    assert!(reject_secret_key("adapter_mode").is_ok());
}

#[test]
fn keychain_double_never_writes_sqlite() {
    let (_dir, lib, secrets) = open_temp_lib();
    secrets.set_secret(mineru_account(), "secret-token-value").unwrap();
    lib.upsert_secret_ref("mineru_api", mineru_account()).unwrap();
    lib.put_setting("mineru_endpoint", "https://mineru.net").unwrap();
    assert!(lib.put_setting("mineru_api_key", "nope").is_err());
    assert!(lib.secrets_in_sqlite().unwrap().is_empty());
    let settings = load_settings(&lib, &secrets).unwrap();
    assert!(settings.mineru_key_saved);
    assert_eq!(
        secrets.get_secret(mineru_account()).unwrap().as_deref(),
        Some("secret-token-value")
    );
}

#[test]
fn cloud_mineru_v4_upload_poll_and_extract() {
    let dir = tempdir().unwrap();
    let zip_bytes = {
        let zip_path = dir.path().join("cloud.zip");
        let file = fs::File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        zip.start_file("full.md", opts).unwrap();
        zip.write_all(b"# Cloud extract\n").unwrap();
        zip.start_file("content_list.json", opts).unwrap();
        zip.write_all(b"[]").unwrap();
        zip.finish().unwrap();
        fs::read(zip_path).unwrap()
    };

    let mut server = mockito::Server::new();
    let zip_url = format!("{}/result.zip", server.url());
    let apply = server
        .mock("POST", "/api/v4/file-urls/batch")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(format!(
            r#"{{"code":0,"msg":"ok","data":{{"batch_id":"batch-1","file_urls":["{}/upload"]}}}}"#,
            server.url()
        ))
        .create();
    let upload = server
        .mock("PUT", "/upload")
        .with_status(200)
        .create();
    let poll = server
        .mock("GET", "/api/v4/extract-results/batch/batch-1")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(format!(
            r#"{{"code":0,"data":{{"extract_result":[{{"file_name":"sample.pdf","state":"done","full_zip_url":"{zip_url}"}}]}}}}"#
        ))
        .create();
    let download = server
        .mock("GET", "/result.zip")
        .with_status(200)
        .with_body(zip_bytes)
        .create();

    let source = dir.path().join("sample.pdf");
    fs::write(&source, b"%PDF-cloud").unwrap();
    let extract = dir.path().join("extract");
    let parsed = parse_cloud_v4(&server.url(), "test-token", &source, &extract).unwrap();
    assert!(parsed.markdown.contains("Cloud extract"));
    apply.assert();
    upload.assert();
    poll.assert();
    download.assert();
}

#[test]
fn mineru_zip_extracts_markdown_and_images() {
    let dir = tempdir().unwrap();
    let zip_path = dir.path().join("result.zip");
    {
        let file = fs::File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        zip.start_file("full.md", opts).unwrap();
        zip.write_all(b"# Title\n\n![g](images/velocity.png)\n").unwrap();
        zip.start_file("images/velocity.png", opts).unwrap();
        zip.write_all(&fs::read(crate::adapters::mock::fixture_dir().join("images/velocity.png")).unwrap())
            .unwrap();
        zip.finish().unwrap();
    }
    let extract = dir.path().join("extract");
    extract_zip_bytes(&fs::read(zip_path).unwrap(), &extract).unwrap();
    assert!(extract.join("full.md").exists());
    assert!(extract.join("images/velocity.png").exists());
}

#[test]
fn mock_ingest_import_review_save() {
    let (dir, lib, secrets) = open_temp_lib();
    lib.put_setting("adapter_mode", "mock").unwrap();
    let source = dir.path().join("calc-bc-sample.pdf");
    fs::write(&source, b"%PDF-mock").unwrap();
    let ctx = IngestContext {
        lib: &lib,
        secrets: &secrets,
    };
    let import_id = run_import(&ctx, &source, |_| {}).unwrap();
    let items = lib.review_items_for_import(import_id).unwrap();
    assert_eq!(items.len(), 6, "mock splitter should emit the review set plus compose items");
    assert!(items[0].stimulus.is_some());
    assert_eq!(
        items[0].question.stimulus_group_id,
        items[1].question.stimulus_group_id
    );
    assert!(items[0]
        .question
        .stem_md
        .contains("apforge://image/")
        || items[0]
            .stimulus
            .as_ref()
            .unwrap()
            .body_md
            .contains("apforge://image/"));
    let frq = items.iter().find(|i| i.question.kind == "frq").unwrap();
    assert!(
        frq.question.flags.iter().any(|f| f.contains("Low-resolution"))
            || frq.question.tags.iter().any(|t| t == "low-resolution")
    );
    assert!(
        frq.question.flags.iter().any(|f| f.contains("Missing"))
            || frq.question.tags.iter().any(|t| t == "missing-image")
    );
    assert!(frq.question.images.iter().any(|img| img.missing));

    let first = &items[0].question;
    let edited_stem = format!("{} (reviewed)", first.stem_md);
    save_edit(
        &lib,
        &QuestionEdit {
            id: first.id,
            subject_id: first.subject_id,
            kind: first.kind.clone(),
            stem_md: edited_stem.clone(),
            choices: first.choices.clone(),
            answer_key: first.answer_key.clone(),
            scoring_notes_md: first.scoring_notes_md.clone(),
            explanation_md: first.explanation_md.clone(),
            unit: first.unit.clone(),
            skill: first.skill.clone(),
            difficulty: first.difficulty,
            tags: first.tags.clone(),
            source_year: first.source_year,
            alt_text: Some("Velocity graph".into()),
        },
        None,
    )
    .unwrap();
    let reviewed = lib.load_question(first.id).unwrap();
    assert!(reviewed.stem_md.contains("(reviewed)"));

    let mut edited_choices = first.choices.clone();
    edited_choices[0].text_md = "edited choice text".into();
    save_edit(
        &lib,
        &QuestionEdit {
            id: first.id,
            subject_id: first.subject_id,
            kind: first.kind.clone(),
            stem_md: reviewed.stem_md.clone(),
            choices: edited_choices,
            answer_key: first.answer_key.clone(),
            scoring_notes_md: first.scoring_notes_md.clone(),
            explanation_md: first.explanation_md.clone(),
            unit: first.unit.clone(),
            skill: first.skill.clone(),
            difficulty: first.difficulty,
            tags: first.tags.clone(),
            source_year: first.source_year,
            alt_text: Some("Velocity graph".into()),
        },
        None,
    )
    .unwrap();
    let saved_choice = lib.load_question(first.id).unwrap();
    assert_eq!(saved_choice.choices[0].text_md, "edited choice text");

    approve_question(&lib, &secrets, first.id).unwrap();
    approve_question(&lib, &secrets, items[1].question.id).unwrap();
    let missing = approve_question(&lib, &secrets, frq.question.id);
    assert!(missing.is_err(), "missing image should block approve");

    let approved = lib.approved_questions().unwrap();
    assert_eq!(approved.len(), 2);
    assert!(approved.iter().all(|q| q.status == "approved"));
    assert!(lib.secrets_in_sqlite().unwrap().is_empty());

    let managed = lib.root.join("assets/questions");
    assert!(managed.exists());
    let copied = walkdir::WalkDir::new(&managed)
        .into_iter()
        .flatten()
        .any(|e| e.file_name() == "velocity.png");
    assert!(copied, "referenced images should be copied into assets/questions");
}

#[test]
fn mock_embed_filter_hybrid_search_and_edit() {
    use crate::embed::{embed_approved, embedding_text};
    use crate::models::BankSearchQuery;
    use crate::search::search_bank;

    let (dir, lib, secrets) = open_temp_lib();
    lib.put_setting("adapter_mode", "mock").unwrap();
    lib.put_setting("search_mode", "hybrid").unwrap();
    let source = dir.path().join("calc-bc-sample.pdf");
    fs::write(&source, b"%PDF-mock").unwrap();
    let ctx = IngestContext {
        lib: &lib,
        secrets: &secrets,
    };
    let import_id = run_import(&ctx, &source, |_| {}).unwrap();
    let items = lib.review_items_for_import(import_id).unwrap();
    approve_question(&lib, &secrets, items[0].question.id).unwrap();
    approve_question(&lib, &secrets, items[1].question.id).unwrap();

    assert_eq!(lib.embedding_count().unwrap(), 2, "approve should embed");
    let first = lib.load_question(items[0].question.id).unwrap();
    assert!(
        !first.images.is_empty(),
        "stimulus figures should load with the bank item"
    );
    let text = embedding_text(&lib, &first).unwrap();
    assert!(text.contains("AP Calculus BC"));
    assert!(text.contains("CHA-4.C") || text.contains("FUN-3.A"));
    assert!(text.to_lowercase().contains("acceleration"));

    let batch = embed_approved(&lib, &secrets).unwrap();
    assert_eq!(batch, 2);
    assert_eq!(lib.embedding_count().unwrap(), 2, "incremental embed should skip unchanged rows");

    let filtered = search_bank(
        &lib,
        &secrets,
        &BankSearchQuery {
            query: String::new(),
            subject_id: Some(first.subject_id),
            unit: Some("3".into()),
            kind: Some("mcq".into()),
            has_image: Some(true),
            difficulty: Some(3),
            mode: Some("hybrid".into()),
            sort: None,
            sort_dir: None,
        },
    )
    .unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].question.id, first.id);

    let no_image = search_bank(
        &lib,
        &secrets,
        &BankSearchQuery {
            query: String::new(),
            subject_id: None,
            unit: None,
            kind: None,
            has_image: Some(false),
            difficulty: None,
            mode: None,
            sort: None,
            sort_dir: None,
        },
    )
    .unwrap();
    assert!(
        no_image.iter().all(|hit| hit.question.id != first.id),
        "stimulus figure should count as has-image"
    );

    let hybrid = search_bank(
        &lib,
        &secrets,
        &BankSearchQuery {
            query: "acceleration of the particle".into(),
            subject_id: None,
            unit: None,
            kind: None,
            has_image: None,
            difficulty: None,
            mode: Some("hybrid".into()),
            sort: None,
            sort_dir: None,
        },
    )
    .unwrap();
    assert!(!hybrid.is_empty(), "hybrid search should return mock hits");
    assert_eq!(
        hybrid[0].question.id, first.id,
        "acceleration query should rank the acceleration item first, got {:?}",
        hybrid
            .iter()
            .map(|h| (h.question.id, h.question.stem_md.clone(), h.score))
            .collect::<Vec<_>>()
    );

    let edited = format!("{} edited-bank", first.stem_md);
    save_edit(
        &lib,
        &QuestionEdit {
            id: first.id,
            subject_id: first.subject_id,
            kind: first.kind.clone(),
            stem_md: edited.clone(),
            choices: first.choices.clone(),
            answer_key: first.answer_key.clone(),
            scoring_notes_md: first.scoring_notes_md.clone(),
            explanation_md: Some("Speed falls while velocity stays negative.".into()),
            unit: first.unit.clone(),
            skill: first.skill.clone(),
            difficulty: first.difficulty,
            tags: first.tags.clone(),
            source_year: first.source_year,
            alt_text: Some("Velocity graph".into()),
        },
        None,
    )
    .unwrap();
    crate::embed::embed_question(&lib, &secrets, first.id).unwrap();
    let reloaded = lib.load_question(first.id).unwrap();
    assert!(reloaded.stem_md.contains("edited-bank"));
    assert_eq!(
        reloaded.explanation_md.as_deref(),
        Some("Speed falls while velocity stays negative.")
    );
    let after_edit = embedding_text(&lib, &reloaded).unwrap();
    assert!(after_edit.contains("edited-bank"));
    assert!(lib.secrets_in_sqlite().unwrap().is_empty());
}

#[test]
fn openai_compatible_embeddings_parse_and_mock_http() {
    use crate::adapters::embed::{embeddings_url, parse_embeddings_response, LiveEmbedder};
    use crate::adapters::EmbeddingProvider;

    assert_eq!(
        embeddings_url("https://api.openai.com"),
        "https://api.openai.com/v1/embeddings"
    );
    assert_eq!(
        embeddings_url("http://127.0.0.1:11434/v1"),
        "http://127.0.0.1:11434/v1/embeddings"
    );

    let parsed = parse_embeddings_response(
        &serde_json::json!({
            "data": [
                {"index": 0, "embedding": [0.0, 3.0, 4.0]}
            ]
        }),
        1,
        3,
    )
    .unwrap();
    assert!((parsed[0][1] - 0.6).abs() < 1e-5);

    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/v1/embeddings")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"data":[{"index":0,"embedding":[1.0,0.0,0.0,0.0]}]}"#)
        .create();
    let embedder = LiveEmbedder {
        endpoint: server.url(),
        model: "nomic-embed-text".into(),
        api_key: String::new(),
        dimensions: 4,
        requires_key: false,
    };
    let vectors = embedder.embed(&["particle velocity".into()]).unwrap();
    assert_eq!(vectors[0].len(), 4);
    mock.assert();
}

#[test]
fn image_refs_rewrite_to_stable_ids() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let extract = crate::adapters::mock::fixture_dir();
    let markdown = "See ![Velocity versus time](images/velocity.png)";
    assert_eq!(collect_image_refs(markdown).len(), 1);
    let uuid = "q-test";
    lib.conn
        .execute(
            "INSERT INTO questions(uuid, subject_id, kind, stem_md, status, created_at, updated_at)
             VALUES (?1, 2, 'mcq', ?2, 'draft', 'now', 'now')",
            rusqlite::params![uuid, markdown],
        )
        .unwrap();
    let qid = lib.conn.last_insert_rowid();
    let (rewritten, flags) =
        persist_question_images(&lib, qid, uuid, &extract, markdown, "stem").unwrap();
    assert!(rewritten.contains("apforge://image/"));
    assert!(flags.is_empty());
    let q = lib.load_question(qid).unwrap();
    assert_eq!(q.images.len(), 1);
    assert_eq!(q.images[0].width, Some(640));
    assert!(q.images[0].aspect_ratio.unwrap() > 1.0);
}

#[test]
fn mock_compose_qa_compile_and_export() {
    use crate::compile::{compile_exam, detect_engine};
    use crate::compose::{compose_exam, parse_natural_language};
    use crate::export::export_exam;
    use crate::models::ComposeRequest;
    use crate::qa::run_qa;

    let (dir, lib, secrets) = open_temp_lib();
    lib.put_setting("adapter_mode", "mock").unwrap();
    let source = dir.path().join("calc-bc-sample.pdf");
    fs::write(&source, b"%PDF-mock").unwrap();
    let ctx = IngestContext {
        lib: &lib,
        secrets: &secrets,
    };
    let import_id = run_import(&ctx, &source, |_| {}).unwrap();
    let items = lib.review_items_for_import(import_id).unwrap();
    for item in &items {
        let _ = approve_question(&lib, &secrets, item.question.id);
    }
    crate::embed::embed_approved(&lib, &secrets).unwrap();
    assert!(lib.approved_questions().unwrap().len() >= 4);

    let blueprint = parse_natural_language(
        &lib,
        "AP Calculus BC unit 3, 2 MCQ, 1 FRQ, difficulty 3, 45 minutes, include figures, exclude recent items",
    )
    .unwrap();
    assert_eq!(blueprint.subject_code, "CALC_BC");
    assert_eq!(blueprint.mcq_count, 2);
    assert_eq!(blueprint.frq_count, 1);
    assert!(blueprint.must_include_figures);
    assert!(blueprint.exclude_recent);
    assert!(blueprint.units.iter().any(|u| u == "3"));

    let exam = compose_exam(
        &lib,
        &secrets,
        &ComposeRequest {
            request_text: Some(
                "AP Calculus BC unit 3, 2 MCQ, 1 FRQ, difficulty 3, 45 minutes, include figures, exclude recent items"
                    .into(),
            ),
            blueprint: None,
        },
    )
    .unwrap();
    assert!(!exam.items.is_empty());
    assert!(
        exam.items.iter().any(|item| item.question.images.iter().any(|img| !img.missing)),
        "composed exam should keep a figure"
    );
    assert!(
        exam.items
            .iter()
            .all(|item| item.question.source_year.unwrap_or(0) < 2024),
        "recent items should be excluded"
    );
    let stim_ids: Vec<_> = exam
        .items
        .iter()
        .filter_map(|item| item.question.stimulus_group_id)
        .collect();
    if let Some(group) = stim_ids.first() {
        let siblings = lib.stimulus_siblings(*group).unwrap();
        for sibling in siblings {
            assert!(
                exam.items.iter().any(|item| item.question_id == sibling),
                "stimulus group {group} should stay intact"
            );
        }
    }
    assert!(exam.items.iter().any(|item| {
        item.question.stem_md.contains('$') || item.question.stem_md.contains("v(t)")
    }));

    let qa = run_qa(&lib, &exam).unwrap();
    assert!(qa.ok, "QA issues: {:?}", qa.issues);
    let rendered = crate::latex::render_exam(&lib, &exam).unwrap();
    let student_tex = fs::read_to_string(&rendered.student_tex).unwrap();
    assert!(
        student_tex.contains("Use the graph for Questions 1 and 2.\\par"),
        "stimulus should end as its own paragraph"
    );
    assert!(
        student_tex.contains("\\par\n\\noindent\\textbf{1.}"),
        "question 1 should start as its own numbered item"
    );
    assert!(
        !student_tex.contains("Questions 1 and 2.\n\\vspace")
            && !student_tex.contains("Questions 1 and 2. 1."),
        "question 1 must not be jammed into the stimulus sentence"
    );

    let engine = detect_engine().expect("Tectonic or pdflatex must be available");
    let compiled = compile_exam(&lib, &secrets, exam.id).unwrap();
    assert_eq!(compiled.engine, engine);
    assert_eq!(
        compiled.student.tectonic_status, "succeeded",
        "student compile failed: {:?}",
        compiled.student.log_text
    );
    assert_eq!(
        compiled.teacher.tectonic_status, "succeeded",
        "teacher compile failed: {:?}",
        compiled.teacher.log_text
    );
    let student_pdf = lib.root.join(compiled.student.pdf_rel_path.unwrap());
    let teacher_pdf = lib.root.join(compiled.teacher.pdf_rel_path.unwrap());
    assert!(student_pdf.exists());
    assert!(teacher_pdf.exists());
    assert!(fs::read(&student_pdf).unwrap().starts_with(b"%PDF"));
    assert!(fs::read(&teacher_pdf).unwrap().starts_with(b"%PDF"));

    let exported = export_exam(&lib, &secrets, exam.id).unwrap();
    assert!(std::path::Path::new(&exported.student_pdf).exists());
    assert!(std::path::Path::new(&exported.teacher_pdf).exists());
    assert!(std::path::Path::new(&exported.latex_zip).exists());
    let history = lib.exam_history().unwrap();
    assert!(history.iter().any(|row| row.exam_id == exam.id));
    assert!(lib.secrets_in_sqlite().unwrap().is_empty());
}

#[test]
fn first_launch_defaults_to_mock_without_keys() {
    use crate::onboarding::{complete_onboarding, init_default_library, onboarding_state};

    let (_dir, lib, secrets) = open_temp_lib();
    init_default_library(&lib).unwrap();
    let state = onboarding_state(&lib, &secrets).unwrap();
    assert!(!state.complete);
    assert_eq!(state.adapter_mode, "mock");
    assert_eq!(state.connectivity, "mock");
    assert_eq!(state.default_template, "mixed");
    assert!(
        lib.root.join("templates").join("default-mixed.txt").exists(),
        "default template marker should be written"
    );

    let finished = complete_onboarding(&lib, &secrets, true, "mixed").unwrap();
    assert!(finished.complete);
    assert_eq!(finished.adapter_mode, "mock");
    let settings = load_settings(&lib, &secrets).unwrap();
    assert!(settings.onboarding_complete);
    assert_eq!(settings.adapter_mode, "mock");
    assert!(lib.secrets_in_sqlite().unwrap().is_empty());
}

#[test]
fn bundled_tectonic_is_detected() {
    use crate::compile::{detect_engine, tectonic_binary};
    let path = tectonic_binary().expect("bundled or PATH Tectonic");
    assert!(path.exists(), "tectonic path {}", path.display());
    assert_eq!(detect_engine().unwrap(), "tectonic");
}

#[test]
fn compile_settings_can_request_xelatex_when_missing() {
    use crate::compile::detect_engine_with;
    if crate::compile::engine_availability().xelatex {
        assert_eq!(detect_engine_with("xelatex").unwrap(), "xelatex");
    } else {
        let err = detect_engine_with("xelatex").unwrap_err().to_string();
        assert!(err.contains("XeLaTeX"), "{err}");
    }
}

#[test]
fn smoke_mock_import_review_bank_compose_compile_export() {
    use crate::compile::compile_exam;
    use crate::compose::compose_exam;
    use crate::export::export_exam;
    use crate::models::{BankSearchQuery, ComposeRequest};
    use crate::onboarding::init_default_library;
    use crate::search::search_bank;

    let (dir, lib, secrets) = open_temp_lib();
    init_default_library(&lib).unwrap();
    lib.put_setting("adapter_mode", "mock").unwrap();
    let source = dir.path().join("calc-bc-sample.pdf");
    fs::write(&source, b"%PDF-mock").unwrap();
    let ctx = IngestContext {
        lib: &lib,
        secrets: &secrets,
    };
    let import_id = run_import(&ctx, &source, |_| {}).unwrap();
    let items = lib.review_items_for_import(import_id).unwrap();
    assert!(!items.is_empty(), "import should produce review items");
    let mut approved = 0usize;
    for item in &items {
        if approve_question(&lib, &secrets, item.question.id).is_ok() {
            approved += 1;
        }
    }
    assert!(approved >= 4, "review should approve the mock bank items");
    crate::embed::embed_approved(&lib, &secrets).unwrap();

    let hits = search_bank(
        &lib,
        &secrets,
        &BankSearchQuery {
            query: "acceleration of the particle".into(),
            subject_id: None,
            unit: None,
            kind: None,
            has_image: None,
            difficulty: None,
            mode: Some("hybrid".into()),
            sort: None,
            sort_dir: None,
        },
    )
    .unwrap();
    assert!(!hits.is_empty(), "bank search should find approved items");

    let exam = compose_exam(
        &lib,
        &secrets,
        &ComposeRequest {
            request_text: Some(
                "AP Calculus BC unit 3, 2 MCQ, 1 FRQ, difficulty 3, 45 minutes, include figures, exclude recent items"
                    .into(),
            ),
            blueprint: None,
        },
    )
    .unwrap();
    let compiled = compile_exam(&lib, &secrets, exam.id).unwrap();
    assert_eq!(compiled.student.tectonic_status, "succeeded");
    let exported = export_exam(&lib, &secrets, exam.id).unwrap();
    assert!(std::path::Path::new(&exported.student_pdf).exists());
    assert!(std::path::Path::new(&exported.teacher_pdf).exists());
    assert!(std::path::Path::new(&exported.latex_zip).exists());
}

#[test]
fn mock_fixture_path_does_not_contain_build_checkout() {
    let path = crate::adapters::mock::fixture_dir();
    let rendered = path.to_string_lossy();
    let manifest = env!("CARGO_MANIFEST_DIR");
    let checkout = std::path::Path::new(manifest)
        .parent()
        .expect("crate lives in the repository checkout")
        .to_string_lossy();
    assert!(
        !rendered.contains(manifest) && !rendered.contains(checkout.as_ref()),
        "mock fixture path must not contain the build checkout, got {rendered}"
    );
    assert!(
        path.join("full.md").is_file() && path.join("content_list.json").is_file(),
        "mock fixtures should be readable from {rendered}"
    );
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "macOS Keychain can show a SecurityAgent prompt that blocks unattended cargo test"]
fn macos_keychain_roundtrip() {
    use crate::keychain::OsKeychain;
    let store = OsKeychain;
    let account = "m4_keychain_probe";
    store
        .set_secret(account, "probe-value-not-a-real-key")
        .expect("Keychain write");
    let read = store.get_secret(account).expect("Keychain read");
    assert_eq!(read.as_deref(), Some("probe-value-not-a-real-key"));
    store.delete_secret(account).expect("Keychain delete");
    assert!(store.get_secret(account).unwrap().is_none());
}

#[test]
fn live_html_response_reports_status_and_excerpt() {
    use crate::adapters::mineru::parse_cloud_v4;

    let dir = tempdir().unwrap();
    let source = dir.path().join("sample.pdf");
    fs::write(&source, b"%PDF-cloud").unwrap();
    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/api/v4/file-urls/batch")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body("<html><body>gateway timeout</body></html>")
        .create();

    let err = parse_cloud_v4(&server.url(), "test-token", &source, &dir.path().join("extract"))
        .unwrap_err()
        .to_string();
    assert!(
        !err.contains("error decoding response body"),
        "opaque decode error leaked: {err}"
    );
    assert!(err.contains("HTTP 200"), "{err}");
    assert!(err.contains("gateway timeout"), "{err}");
    mock.assert();
}

#[test]
fn live_gzip_json_response_decodes() {
    use crate::adapters::embed::LiveEmbedder;
    use crate::adapters::EmbeddingProvider;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(br#"{"data":[{"index":0,"embedding":[1.0,0.0,0.0,0.0]}]}"#)
        .unwrap();
    let gz = encoder.finish().unwrap();

    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/v1/embeddings")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_header("content-encoding", "gzip")
        .with_body(gz)
        .create();
    let embedder = LiveEmbedder {
        endpoint: server.url(),
        model: "nomic-embed-text".into(),
        api_key: String::new(),
        dimensions: 4,
        requires_key: false,
    };
    let vectors = embedder.embed(&["particle velocity".into()]).unwrap();
    assert_eq!(vectors[0].len(), 4);
    mock.assert();
}

#[test]
fn live_mineru_missing_key_fails_without_http() {
    use crate::adapters::mineru::parse_cloud_v4;
    use std::time::Instant;

    let dir = tempdir().unwrap();
    let source = dir.path().join("sample.pdf");
    fs::write(&source, b"%PDF-cloud").unwrap();
    let started = Instant::now();
    let err = parse_cloud_v4("https://mineru.net", "  ", &source, &dir.path().join("extract"))
        .unwrap_err()
        .to_string();
    assert!(started.elapsed().as_secs() < 2, "missing key should fail immediately");
    assert!(err.contains("MinerU API key"), "{err}");
}

#[test]
fn repair_markdown_closes_the_broken_dfrac_stem() {
    assert_eq!(
        crate::compile::repair_markdown("Evaluate $\\dfrac{1}{2$."),
        "Evaluate $\\dfrac{1}{2}$."
    );
}

#[test]
fn live_http_401_reports_status_and_excerpt() {
    use crate::adapters::mineru::parse_cloud_v4;

    let dir = tempdir().unwrap();
    let source = dir.path().join("sample.pdf");
    fs::write(&source, b"%PDF-cloud").unwrap();
    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/api/v4/file-urls/batch")
        .with_status(401)
        .with_header("content-type", "text/plain")
        .with_body("login required")
        .create();
    let err = parse_cloud_v4(&server.url(), "bad-token", &source, &dir.path().join("extract"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("HTTP 401"), "{err}");
    assert!(err.contains("login required"), "{err}");
    mock.assert();
}
