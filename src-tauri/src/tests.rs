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
    assert_eq!(items.len(), 3, "mock splitter should emit three items");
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

    approve_question(&lib, first.id).unwrap();
    approve_question(&lib, items[1].question.id).unwrap();
    let missing = approve_question(&lib, frq.question.id);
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
