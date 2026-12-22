use crate::db::{Library, NewQuestion};
use crate::ingest::{approve_question, run_import, IngestContext};
use crate::keychain::{embedding_account, llm_account, MemoryKeychain, SecretStore};
use crate::models::{BankSearchQuery, Choice, ComposeRequest, QuestionEdit};
use std::fs;
use tempfile::tempdir;

fn open_temp_lib() -> (tempfile::TempDir, Library, MemoryKeychain) {
    let dir = tempdir().unwrap();
    let lib = Library::open(dir.path()).unwrap();
    lib.put_setting("adapter_mode", "mock").unwrap();
    (dir, lib, MemoryKeychain::default())
}

fn five_choices() -> Vec<Choice> {
    ["A", "B", "C", "D", "E"]
        .iter()
        .map(|key| Choice {
            key: (*key).into(),
            text_md: format!("choice {key}"),
        })
        .collect()
}

fn insert_approved(lib: &Library, subject: &str, stem: &str, import_id: i64) -> i64 {
    let subject_id = lib.subject_id_for_code(subject).unwrap();
    let uuid = uuid::Uuid::new_v4().to_string();
    let choices = five_choices();
    lib.insert_question(NewQuestion {
        uuid: &uuid,
        subject_id,
        stimulus_group_id: None,
        kind: "mcq",
        stem_md: stem,
        choices: &choices,
        answer_key: Some("A"),
        explanation_md: None,
        scoring_notes_md: None,
        unit: Some("1"),
        skill: None,
        difficulty: Some(3),
        calculator: None,
        status: "approved",
        import_id,
    })
    .unwrap()
}

fn query(text: &str, mode: &str) -> BankSearchQuery {
    BankSearchQuery {
        query: text.into(),
        subject_id: None,
        unit: None,
        kind: None,
        has_image: None,
        difficulty: None,
        mode: Some(mode.into()),
        sort: None,
        sort_dir: None,
    }
}

fn mock_import(lib: &Library, secrets: &MemoryKeychain, dir: &std::path::Path) -> i64 {
    let source = dir.join("calc-bc-sample.pdf");
    fs::write(&source, b"%PDF-mock").unwrap();
    let ctx = IngestContext { lib, secrets };
    run_import(&ctx, &source, |_| {}).unwrap()
}

// ---------- exam request parsing ----------

#[test]
fn natural_language_difficulty_reads_the_number_after_the_label() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let bp = crate::compose::parse_natural_language(
        &lib,
        "AP Calculus BC unit 3, 2 MCQ, 1 FRQ, difficulty 3, 45 minutes",
    )
    .unwrap();
    assert_eq!(bp.mcq_count, 2);
    assert_eq!(bp.frq_count, 1);
    assert_eq!(bp.difficulty, Some(3));
    assert_eq!(bp.time_limit_minutes, Some(45));

    let bp = crate::compose::parse_natural_language(
        &lib,
        "Calculus BC, 45 minutes, difficulty 4, 3 MCQ",
    )
    .unwrap();
    assert_eq!(bp.difficulty, Some(4));
    assert_eq!(bp.mcq_count, 3);
    assert_eq!(bp.time_limit_minutes, Some(45));

    let bp = crate::compose::parse_natural_language(&lib, "Calculus BC unit 2 difficulty 4").unwrap();
    assert_eq!(bp.difficulty, Some(4));
    assert_eq!(bp.units, vec!["2".to_string()]);
}

#[test]
fn natural_language_without_counts_uses_defaults() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let bp = crate::compose::parse_natural_language(&lib, "").unwrap();
    assert_eq!(bp.subject_code, "CALC_BC");
    assert_eq!((bp.mcq_count, bp.frq_count), (2, 1));
    assert_eq!(bp.difficulty, None);
    assert_eq!(bp.time_limit_minutes, None);
    assert!(!bp.must_include_figures && !bp.exclude_recent);

    let bp = crate::compose::parse_natural_language(&lib, "AP Statistics practice").unwrap();
    assert_eq!(bp.subject_code, "STATS");
}

// ---------- FTS5 keyword index ----------

#[test]
fn keyword_search_forgets_terms_removed_by_an_edit() {
    let (dir, lib, secrets) = open_temp_lib();
    let import_id = mock_import(&lib, &secrets, dir.path());
    let items = lib.review_items_for_import(import_id).unwrap();
    let first = items[0].question.clone();
    approve_question(&lib, &secrets, first.id).unwrap();

    let hits = crate::search::search_bank(&lib, &secrets, &query("acceleration", "fts")).unwrap();
    assert!(hits.iter().any(|h| h.question.id == first.id));

    crate::ingest::save_edit(
        &lib,
        &QuestionEdit {
            id: first.id,
            subject_id: first.subject_id,
            kind: first.kind.clone(),
            stem_md: "The jerk of the particle at $t = 2$ is".into(),
            choices: first.choices.clone(),
            answer_key: first.answer_key.clone(),
            scoring_notes_md: first.scoring_notes_md.clone(),
            explanation_md: first.explanation_md.clone(),
            unit: first.unit.clone(),
            skill: first.skill.clone(),
            difficulty: first.difficulty,
            tags: first.tags.clone(),
            source_year: first.source_year,
            alt_text: None,
        },
        None,
    )
    .unwrap();

    let stale = crate::search::search_bank(&lib, &secrets, &query("acceleration", "fts")).unwrap();
    assert!(
        stale.iter().all(|h| h.question.id != first.id),
        "edited stem no longer says acceleration, but keyword search still matched it"
    );
    let fresh = crate::search::search_bank(&lib, &secrets, &query("jerk", "fts")).unwrap();
    assert!(fresh.iter().any(|h| h.question.id == first.id));
}

#[test]
fn migration_rebuilds_a_legacy_contentless_fts_index() {
    let dir = tempdir().unwrap();
    let secrets = MemoryKeychain::default();
    let id = {
        let lib = Library::open(dir.path()).unwrap();
        lib.conn
            .execute_batch(
                "DROP TABLE questions_fts;
                 CREATE VIRTUAL TABLE questions_fts USING fts5(
                   stem_md, choices_text, explanation_md, tags, unit, skill,
                   content = '', tokenize = 'porter unicode61');
                 DELETE FROM schema_migrations WHERE version >= 4;",
            )
            .unwrap();
        let import_id = lib.create_import("legacy", "pdf").unwrap();
        let subject_id = lib.subject_id_for_code("CALC_BC").unwrap();
        let choices = five_choices();
        lib.conn
            .execute(
                "INSERT INTO questions(uuid, subject_id, kind, stem_md, choices_json, answer_key, status, import_id, created_at, updated_at)
                 VALUES ('legacy-1', ?1, 'mcq', 'Estimate the integral with a Riemann sum', ?2, 'A', 'approved', ?3, 'now', 'now')",
                rusqlite::params![subject_id, serde_json::to_string(&choices).unwrap(), import_id],
            )
            .unwrap();
        lib.conn.last_insert_rowid()
    };
    let lib = Library::open(dir.path()).unwrap();
    let sql: String = lib
        .conn
        .query_row("SELECT sql FROM sqlite_master WHERE name = 'questions_fts'", [], |r| r.get(0))
        .unwrap();
    assert!(sql.contains("contentless_delete"), "{sql}");
    let hits = crate::search::search_bank(&lib, &secrets, &query("riemann", "fts")).unwrap();
    assert_eq!(hits.iter().map(|h| h.question.id).collect::<Vec<_>>(), vec![id]);
    let version: i64 = lib
        .conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 6);
}

#[test]
fn keyword_search_tolerates_fts_syntax_characters() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let id = insert_approved(&lib, "CALC_BC", "Find the derivative of x^2 + 3x", import_id);
    for text in [
        "\"derivative",
        "derivative AND OR",
        "x^2 + (3x)*",
        "NEAR(",
        "(derivative)",
        "-derivative",
        "''",
        "   ",
        "微积分",
    ] {
        let hits = crate::search::search_bank(&lib, &secrets, &query(text, "fts"))
            .unwrap_or_else(|e| panic!("query {text:?} failed: {e}"));
        if text.contains("derivative") {
            assert!(hits.iter().any(|h| h.question.id == id), "query {text:?}");
        }
    }
}

#[test]
fn keyword_search_matches_ced_tags_and_function_notation() {
    let (dir, lib, secrets) = open_temp_lib();
    let import_id = mock_import(&lib, &secrets, dir.path());
    let first = lib.review_items_for_import(import_id).unwrap()[0].question.clone();
    approve_question(&lib, &secrets, first.id).unwrap();
    assert!(first.tags.iter().any(|t| t == "CHA-4.C"), "{:?}", first.tags);
    for text in ["CHA-4.C", "cha-4.c", "acceleration t = 2"] {
        let hits = crate::search::search_bank(&lib, &secrets, &query(text, "fts")).unwrap();
        assert!(
            hits.iter().any(|h| h.question.id == first.id),
            "keyword query {text:?} missed the item"
        );
    }
}

// ---------- sqlite-vec semantic search ----------

#[test]
fn semantic_search_keeps_filtered_candidates_outside_global_top_k() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    for n in 0..20 {
        insert_approved(
            &lib,
            "CALC_AB",
            &format!("acceleration of the particle velocity graph item {n}"),
            import_id,
        );
    }
    let stats = insert_approved(&lib, "STATS", "sampling distribution of the sample mean", import_id);
    crate::embed::embed_approved(&lib, &secrets).unwrap();

    let mut q = query("acceleration of the particle", "vector");
    q.subject_id = Some(lib.subject_id_for_code("STATS").unwrap());
    let hits = crate::search::search_bank(&lib, &secrets, &q).unwrap();
    assert_eq!(
        hits.iter().map(|h| h.question.id).collect::<Vec<_>>(),
        vec![stats],
        "the only Statistics item must come back from a filtered semantic search"
    );
}

#[test]
fn similar_questions_can_return_every_other_item() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let ids: Vec<i64> = (0..4)
        .map(|n| insert_approved(&lib, "CALC_AB", &format!("limit of a rational function {n}"), import_id))
        .collect();
    crate::embed::embed_approved(&lib, &secrets).unwrap();
    let similar = crate::search::similar_questions(&lib, &secrets, ids[0], 12).unwrap();
    assert_eq!(similar.len(), 3);
    assert!(similar.iter().all(|h| h.question.id != ids[0]));
}

// ---------- embeddings ----------

#[test]
fn embedding_dimensions_and_key_rules() {
    use crate::adapters::embed::{default_endpoint_for, dimensions_for, requires_key};
    assert_eq!(dimensions_for("text-embedding-3-small"), 1536);
    assert_eq!(dimensions_for("bge-m3"), 1024);
    assert_eq!(dimensions_for("nomic-embed-text"), 768);
    assert_eq!(dimensions_for("some-unknown-model"), 384);
    assert_eq!(default_endpoint_for("bge-m3"), "http://127.0.0.1:11434");
    assert_eq!(default_endpoint_for("text-embedding-3-small"), "https://api.openai.com");
    assert!(!requires_key("text-embedding-3-small", "http://localhost:8080"));
    assert!(!requires_key("nomic-embed-text", "http://127.0.0.1:11434"));
    assert!(requires_key("text-embedding-3-small", "https://api.openai.com"));
    assert!(!requires_key("mock-embed", "https://api.openai.com"));
}

#[test]
fn live_remote_embedder_without_key_fails_before_any_request() {
    use crate::adapters::embed::LiveEmbedder;
    use crate::adapters::EmbeddingProvider;
    let mut server = mockito::Server::new();
    let never = server.mock("POST", "/v1/embeddings").expect(0).create();
    let embedder = LiveEmbedder {
        endpoint: server.url(),
        model: "text-embedding-3-small".into(),
        api_key: "  ".into(),
        dimensions: 1536,
        requires_key: true,
    };
    let err = embedder.embed(&["x".into()]).unwrap_err().to_string();
    assert!(err.contains("embedding API key"), "{err}");
    assert!(embedder.embed(&[]).unwrap().is_empty());
    never.assert();
}

#[test]
fn local_embedder_sends_no_authorization_header() {
    use crate::adapters::embed::LiveEmbedder;
    use crate::adapters::EmbeddingProvider;
    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/v1/embeddings")
        .match_header("authorization", mockito::Matcher::Missing)
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"data":[{"index":0,"embedding":[3.0,4.0]}]}"#)
        .create();
    let embedder = LiveEmbedder {
        endpoint: format!("{}/v1/", server.url()),
        model: "nomic-embed-text".into(),
        api_key: String::new(),
        dimensions: 2,
        requires_key: false,
    };
    let v = embedder.embed(&["x".into()]).unwrap();
    assert!((v[0][0] - 0.6).abs() < 1e-6 && (v[0][1] - 0.8).abs() < 1e-6);
    mock.assert();
}

#[test]
fn malformed_embedding_payloads_are_rejected() {
    use crate::adapters::embed::parse_embeddings_response;
    use serde_json::json;
    let cases = [
        json!({}),
        json!({"data": "nope"}),
        json!({"data": []}),
        json!({"data": [{"index": 5, "embedding": [1.0, 0.0]}]}),
        json!({"data": [{"index": 0}]}),
        json!({"data": [{"index": 0, "embedding": [1.0, 0.0, 0.0]}]}),
    ];
    for case in cases {
        assert!(parse_embeddings_response(&case, 1, 2).is_err(), "{case}");
    }
    let dup = json!({"data": [
        {"index": 0, "embedding": [1.0, 0.0]},
        {"index": 0, "embedding": [0.0, 1.0]}
    ]});
    assert!(parse_embeddings_response(&dup, 2, 2).is_err(), "duplicate index leaves a gap");
    let reordered = json!({"data": [
        {"index": 1, "embedding": [0.0, 2.0]},
        {"index": 0, "embedding": [2.0, 0.0]}
    ]});
    let parsed = parse_embeddings_response(&reordered, 2, 2).unwrap();
    assert_eq!(parsed[0], vec![1.0, 0.0]);
    assert_eq!(parsed[1], vec![0.0, 1.0]);
}

#[test]
fn mock_mode_ignores_live_embedding_model_and_missing_key() {
    let (_dir, lib, secrets) = open_temp_lib();
    lib.put_setting("embedding_model", "text-embedding-3-small").unwrap();
    assert!(secrets.get_secret(embedding_account()).unwrap().is_none());
    let embedder = crate::embed::build_embedder(&lib, &secrets).unwrap();
    assert_eq!(embedder.model_name(), "mock-embed");
    let v = embedder.embed(&["acceleration".into()]).unwrap();
    assert_eq!(v[0].len(), embedder.dimensions());
}

// ---------- schema and settings ----------

#[test]
fn reopening_a_library_is_idempotent() {
    let dir = tempdir().unwrap();
    {
        let lib = Library::open(dir.path()).unwrap();
        lib.put_setting("search_mode", "fts").unwrap();
    }
    let lib = Library::open(dir.path()).unwrap();
    let lib2 = Library::open(dir.path());
    assert!(lib2.is_ok());
    let migrations: i64 = lib
        .conn
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
        .unwrap();
    let max: i64 = lib
        .conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(migrations, max, "each migration should be recorded exactly once");
    assert_eq!(lib.subjects().unwrap().len(), 10);
    assert_eq!(lib.get_setting("search_mode").unwrap().as_deref(), Some("fts"));
    let names: Vec<String> = lib.embedding_models().unwrap().into_iter().map(|m| m.name).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(names.len(), unique.len(), "embedding model catalog duplicated: {names:?}");
}

#[test]
fn settings_without_keychain_entries_report_no_saved_keys() {
    let (_dir, lib, secrets) = open_temp_lib();
    let settings = crate::settings::load_settings(&lib, &secrets).unwrap();
    assert!(!settings.mineru_key_saved && !settings.llm_key_saved && !settings.embedding_key_saved);
    assert_eq!(settings.adapter_mode, "mock");
    let mut next = settings.clone();
    next.tectonic_timeout_sec = 99_999;
    next.compile_engine = "lualatex".into();
    next.default_template = "weird".into();
    crate::settings::save_public_settings(&lib, &next).unwrap();
    let saved = crate::settings::load_settings(&lib, &secrets).unwrap();
    assert_eq!(saved.tectonic_timeout_sec, 600);
    assert_eq!(saved.compile_engine, "auto");
    assert_eq!(saved.default_template, "mixed");
    assert!(lib.secrets_in_sqlite().unwrap().is_empty());
}

#[test]
fn live_mode_without_keys_fails_with_a_settings_hint() {
    let (dir, lib, secrets) = open_temp_lib();
    lib.put_setting("adapter_mode", "live").unwrap();
    let source = dir.path().join("x.pdf");
    fs::write(&source, b"%PDF").unwrap();
    let ctx = IngestContext {
        lib: &lib,
        secrets: &secrets,
    };
    let err = run_import(&ctx, &source, |_| {}).unwrap_err().to_string();
    assert!(err.contains("Settings"), "{err}");
}

// ---------- composer ----------

#[test]
fn live_composer_drops_ids_that_were_not_candidates() {
    let (dir, lib, secrets) = open_temp_lib();
    let import_id = mock_import(&lib, &secrets, dir.path());
    let items = lib.review_items_for_import(import_id).unwrap();
    for item in &items {
        let _ = approve_question(&lib, &secrets, item.question.id);
    }
    let approved = lib.approved_question_ids().unwrap();
    let draft = items
        .iter()
        .map(|i| i.question.id)
        .find(|id| !approved.contains(id))
        .expect("the fixture keeps one item with a missing image in review");
    let good = *approved.iter().min().unwrap();

    let mut server = mockito::Server::new();
    let content = serde_json::json!({
        "items": [
            {"question_id": 999_999, "reason": "made up"},
            {"question_id": draft, "reason": "not approved"},
            {"question_id": good, "reason": "real"}
        ],
        "coverage_notes": []
    })
    .to_string();
    let body = serde_json::json!({"choices": [{"message": {"content": content}}]}).to_string();
    let llm = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(body)
        .create();
    lib.put_setting("adapter_mode", "live").unwrap();
    lib.put_setting("llm_endpoint", &server.url()).unwrap();
    secrets.set_secret(llm_account(), "test-only").unwrap();

    let exam = crate::compose::compose_exam(
        &lib,
        &secrets,
        &ComposeRequest {
            request_text: Some("AP Calculus BC unit 3, 1 MCQ".into()),
            blueprint: None,
        },
    )
    .unwrap();
    llm.assert();
    let ids: Vec<i64> = exam.items.iter().map(|i| i.question_id).collect();
    assert!(ids.contains(&good), "{ids:?}");
    assert!(!ids.contains(&draft), "an unapproved item reached the exam: {ids:?}");
    assert!(!ids.contains(&999_999));
}

#[test]
fn live_composer_with_html_body_reports_an_error() {
    let (dir, lib, secrets) = open_temp_lib();
    let import_id = mock_import(&lib, &secrets, dir.path());
    for item in lib.review_items_for_import(import_id).unwrap() {
        let _ = approve_question(&lib, &secrets, item.question.id);
    }
    let mut server = mockito::Server::new();
    server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body("<html><body>gateway</body></html>")
        .create();
    lib.put_setting("adapter_mode", "live").unwrap();
    lib.put_setting("llm_endpoint", &server.url()).unwrap();
    secrets.set_secret(llm_account(), "test-only").unwrap();
    let result = crate::compose::compose_exam(
        &lib,
        &secrets,
        &ComposeRequest {
            request_text: Some("AP Calculus BC 1 MCQ".into()),
            blueprint: None,
        },
    );
    assert!(result.is_err());
    assert!(
        lib.list_exams().unwrap().is_empty(),
        "a failed compose must not leave an empty draft in Exam History"
    );
}

#[test]
fn mock_select_keeps_stimulus_groups_whole() {
    use crate::adapters::composer::mock_select;
    use crate::adapters::CandidateCard;
    let card = |id: i64, kind: &str, group: Option<i64>| CandidateCard {
        question_id: id,
        kind: kind.into(),
        unit: Some("3".into()),
        difficulty: Some(3),
        source_year: None,
        has_figure: group.is_some(),
        stimulus_group_id: group,
        stem: String::new(),
    };
    let bp = crate::models::ExamBlueprint {
        title: "t".into(),
        subject_code: "CALC_BC".into(),
        units: vec!["3".into()],
        mcq_count: 1,
        frq_count: 0,
        difficulty: None,
        time_limit_minutes: None,
        must_include_figures: false,
        exclude_recent: false,
        recent_year_cutoff: 2024,
        request_text: None,
    };
    let picked = mock_select(
        &bp,
        &[card(1, "mcq", Some(7)), card(2, "mcq", Some(7)), card(3, "mcq", None)],
    )
    .unwrap();
    let ids: Vec<i64> = picked.items.iter().map(|i| i.question_id).collect();
    if ids.contains(&1) || ids.contains(&2) {
        assert!(ids.contains(&1) && ids.contains(&2), "{ids:?}");
    }
    assert!(mock_select(&bp, &[]).is_err());
}

// ---------- LaTeX ----------

#[test]
fn latex_escapes_text_and_keeps_math() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let exam_id = lib
        .create_exam("Rates & Ratios #1", None, "mixed", None, None, None)
        .unwrap();
    let exam = lib.load_exam(exam_id).unwrap();
    let out = crate::latex::markdown_to_latex(
        "Cost is 50% of a_b & c #2 {x} ~ ^ \\ and $x_1^2 + \\{y\\}$ then $$\\int_0^1 f$$",
        &exam,
    );
    assert!(out.contains("50\\%"));
    assert!(out.contains("a\\_b \\& c \\#2 \\{x\\} \\textasciitilde{} \\textasciicircum{} \\textbackslash{}"));
    assert!(out.contains("$x_1^2 + \\{y\\}$"), "{out}");
    assert!(out.contains("$$\\int_0^1 f$$"), "{out}");
    assert_eq!(crate::latex::markdown_to_latex("", &exam), "");
    assert_eq!(crate::latex::markdown_to_latex("a\n\nb\nc", &exam), "a\\par b c");
    let missing = crate::latex::markdown_to_latex("![x](apforge://image/424242)", &exam);
    assert!(!missing.contains("includegraphics"));
}

#[test]
fn compile_rejects_an_empty_exam() {
    let (_dir, lib, secrets) = open_temp_lib();
    let exam_id = lib.create_exam("Empty", None, "mixed", None, None, None).unwrap();
    let err = crate::compile::compile_exam(&lib, &secrets, exam_id).unwrap_err().to_string();
    assert!(err.contains("Add questions"), "{err}");
    let qa = crate::qa::run_qa(&lib, &lib.load_exam(exam_id).unwrap()).unwrap();
    assert!(!qa.ok);
}

#[test]
fn engine_timeout_drains_large_output() {
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg("-c")
        .arg("i=0; while [ $i -lt 4000 ]; do echo 'note: downloading a large Tectonic bundle file entry'; echo 'warning: stderr noise line for the pipe' 1>&2; i=$((i+1)); done");
    let start = std::time::Instant::now();
    let output = crate::compile::run_with_timeout(cmd, std::time::Duration::from_secs(20))
        .expect("a chatty engine that exits on its own must not be reported as a timeout");
    assert!(output.status.success());
    assert!(output.stdout.len() > 150_000);
    assert!(output.stderr.len() > 100_000);
    assert!(start.elapsed() < std::time::Duration::from_secs(15));

    let mut slow = std::process::Command::new("/bin/sleep");
    slow.arg("30");
    let err = crate::compile::run_with_timeout(slow, std::time::Duration::from_secs(1)).unwrap_err();
    assert!(err.contains("timed out"), "{err}");
}

// ---------- anti-freeze and concurrency regressions ----------

#[test]
fn similar_questions_reuses_stored_embedding_without_http() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let a = insert_approved(&lib, "CALC_BC", "velocity graph acceleration at t=2", import_id);
    let b = insert_approved(&lib, "CALC_BC", "velocity graph displacement integral", import_id);
    crate::embed::embed_approved(&lib, &secrets).unwrap();
    assert!(lib.load_question_embedding(a).unwrap().is_some());

    // Switch to live mode pointing at an unreachable endpoint with a mockito
    // server that forbids any HTTP call; similarity lookup must still succeed
    // locally from sqlite-vec without making a network request.
    let mut server = mockito::Server::new();
    let never = server.mock("POST", "/v1/embeddings").expect(0).create();
    lib.put_setting("adapter_mode", "live").unwrap();
    lib.put_setting("embedding_endpoint", &server.url()).unwrap();
    lib.put_setting("embedding_model", "mock-embed").unwrap();

    let hits = crate::search::similar_questions(&lib, &secrets, a, 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].question.id, b);
    never.assert();
}

#[test]
fn concurrent_connections_tolerate_parallel_reads_and_writes() {
    let dir = tempdir().unwrap();
    let lib1 = Library::open(dir.path()).unwrap();
    let lib2 = Library::open(dir.path()).unwrap();
    lib1.put_setting("last_workspace", "bank").unwrap();
    assert_eq!(lib2.get_setting("last_workspace").unwrap().as_deref(), Some("bank"));
    lib2.put_setting("last_workspace", "studio").unwrap();
    assert_eq!(lib1.get_setting("last_workspace").unwrap().as_deref(), Some("studio"));
}

#[test]
fn task_registry_pending_and_panic_guard_prevent_hang() {
    use crate::tasks::{TaskRegistry, TaskStatus, TaskType, VecSink};
    use std::sync::Arc;
    let sink = Arc::new(VecSink::default());
    let reg = Arc::new(TaskRegistry::new(sink.clone()));
    reg.register_pending("t_guard", TaskType::ExamCompose, 6);
    let initial = reg.list();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].latest.status, TaskStatus::Pending);

    reg.ensure_terminal_on_exit("t_guard", TaskType::ExamCompose, "simulated worker panic");
    let after = reg.list();
    assert_eq!(after[0].latest.status, TaskStatus::Failed);
    assert!(after[0]
        .latest
        .technical_detail
        .as_deref()
        .unwrap_or("")
        .contains("simulated worker panic"));
}

// ---------- PR 2 core data / QA / export / migration regressions ----------

#[test]
fn saving_edited_question_with_extract_dir_preserves_existing_images() {
    let (dir, lib, secrets) = open_temp_lib();
    let import_id = mock_import(&lib, &secrets, dir.path());
    let items = lib.review_items_for_import(import_id).unwrap();
    let frq = items
        .iter()
        .find(|i| i.question.kind == "frq" && i.question.stem_md.contains("apforge://image/"))
        .expect("fixture FRQ has rewritten apforge://image/ ref");
    let original_non_missing = frq.question.images.iter().filter(|i| !i.missing).count();
    assert!(original_non_missing >= 1);

    let extract = crate::ingest::extract_dir_for(&lib, import_id);
    // Remove only the missing image ref while keeping the existing apforge://image/{id} ref.
    let updated_stem = frq
        .question
        .stem_md
        .replace("![Missing lab photo](images/missing-lab.png)", "");
    crate::ingest::save_edit(
        &lib,
        &QuestionEdit {
            id: frq.question.id,
            subject_id: frq.question.subject_id,
            kind: frq.question.kind.clone(),
            stem_md: updated_stem,
            choices: frq.question.choices.clone(),
            answer_key: frq.question.answer_key.clone(),
            scoring_notes_md: frq.question.scoring_notes_md.clone(),
            explanation_md: frq.question.explanation_md.clone(),
            unit: frq.question.unit.clone(),
            skill: frq.question.skill.clone(),
            difficulty: frq.question.difficulty,
            tags: frq.question.tags.clone(),
            source_year: frq.question.source_year,
            alt_text: None,
        },
        Some(extract.as_path()),
    )
    .unwrap();

    let reloaded = lib.load_question(frq.question.id).unwrap();
    assert!(
        reloaded.images.iter().any(|img| !img.missing),
        "existing apforge://image/ link must survive save_edit with extract_dir"
    );
    assert!(
        reloaded.images.iter().all(|img| !img.missing),
        "removed missing-image ref should no longer be flagged"
    );
}

#[test]
fn qa_ignores_escaped_braces_and_dollars() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let qid = insert_approved(
        &lib,
        "STATS",
        r"Let $S = \{1, 2, 3\}$ and the fee is \$5 with 50% discount.",
        import_id,
    );
    let exam_id = lib
        .create_exam("AP Statistics Practice", None, "ap_mcq", Some(30), None, None)
        .unwrap();
    lib.add_exam_question(exam_id, qid, "test").unwrap();
    let exam = lib.load_exam(exam_id).unwrap();
    let report = crate::qa::run_qa(&lib, &exam).unwrap();
    assert!(
        report.issues.iter().all(|i| i.code != "latex-syntax"),
        "escaped braces/dollars should not trigger latex-syntax: {:?}",
        report.issues
    );
}

#[test]
fn export_preserves_repaired_tex_files_in_zip() {
    let (dir, lib, secrets) = open_temp_lib();
    let import_id = mock_import(&lib, &secrets, dir.path());
    for item in lib.review_items_for_import(import_id).unwrap() {
        let _ = approve_question(&lib, &secrets, item.question.id);
    }
    let exam = crate::compose::compose_exam(
        &lib,
        &secrets,
        &ComposeRequest {
            request_text: Some("AP Calculus BC unit 3, 2 MCQ, 1 FRQ".into()),
            blueprint: None,
        },
    )
    .unwrap();
    let compiled = crate::compile::compile_exam(&lib, &secrets, exam.id).unwrap();
    assert_eq!(compiled.student.tectonic_status, "succeeded");

    // Simulate a repaired marker left in the compiled student.tex.
    let compiled_tex = lib.root.join("compiles").join(&exam.uuid).join("student.tex");
    let mut text = fs::read_to_string(&compiled_tex).unwrap();
    text.push_str("% REPAIRED_MARKER\n");
    fs::write(&compiled_tex, &text).unwrap();

    let exported = crate::export::export_exam(&lib, &secrets, exam.id).unwrap();
    let file = fs::File::open(&exported.latex_zip).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut entry = zip.by_name("student.tex").unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
    assert!(
        content.contains("% REPAIRED_MARKER"),
        "export should package the compiled/repaired student.tex instead of overwriting it"
    );
}

#[test]
fn force_delete_undo_restores_exam_membership_and_embeddings() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let qid = insert_approved(&lib, "CALC_BC", "derivative of sin(x)", import_id);
    crate::embed::embed_approved(&lib, &secrets).unwrap();
    let exam_id = lib
        .create_exam("Calculus Quiz", None, "ap_mcq", Some(20), None, None)
        .unwrap();
    lib.add_exam_question(exam_id, qid, "manual").unwrap();

    let undo = crate::delete::delete_question(&lib, qid, true).unwrap();
    assert!(lib.load_exam(exam_id).unwrap().items.is_empty());
    assert_eq!(lib.embedding_count().unwrap(), 0);

    crate::delete::restore_with_embeddings(&lib, &secrets, &undo).unwrap();
    assert_eq!(lib.load_exam(exam_id).unwrap().items.len(), 1);
    assert_eq!(lib.embedding_count().unwrap(), 1);
}

#[test]
fn duplicate_import_error_classifies_with_import_id_payload() {
    let err = crate::error::AppError::msg("duplicate import 42");
    let rec = crate::tasks::errors::classify(&err, None);
    assert_eq!(rec.code, "import.duplicate");
    assert_eq!(
        rec.suggested_action
            .payload
            .as_ref()
            .and_then(|v| v.get("importId"))
            .and_then(|v| v.as_i64()),
        Some(42)
    );
}

#[test]
fn switching_same_dimension_embedding_model_clears_stale_vectors() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let _qid = insert_approved(&lib, "CALC_BC", "integral of e^x", import_id);
    crate::embed::embed_approved(&lib, &secrets).unwrap();
    assert_eq!(lib.embedding_count().unwrap(), 1);

    // Switch to another 384-dim model: old vectors from the previous model must be cleared.
    lib.ensure_embedding_space(384, "MiniLM local").unwrap();
    assert_eq!(lib.embedding_count().unwrap(), 0);
}

#[test]
fn migration_v6_deduplicates_legacy_embedding_models() {
    let dir = tempdir().unwrap();
    {
        let lib = Library::open(dir.path()).unwrap();
        lib.conn
            .execute(
                "INSERT INTO embedding_models(name, dimensions, provider, created_at)
                 VALUES ('mock-embed', 384, 'local', 'dup')",
                [],
            )
            .unwrap();
        lib.conn
            .execute("DELETE FROM schema_migrations WHERE version >= 6", [])
            .unwrap();
    }
    let lib = Library::open(dir.path()).unwrap();
    let count: i64 = lib
        .conn
        .query_row(
            "SELECT COUNT(*) FROM embedding_models WHERE name = 'mock-embed'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn chinese_natural_language_request_parses_and_uses_ascii_title() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let bp = crate::compose::parse_natural_language(
        &lib,
        "微积分 BC 第 2、3 单元，4 道选择题、2 道简答题，45 分钟，偏难，要有图，不要最近真题",
    )
    .unwrap();
    assert_eq!(bp.subject_code, "CALC_BC");
    assert_eq!(bp.units, vec!["2".to_string(), "3".to_string()]);
    assert_eq!(bp.mcq_count, 4);
    assert_eq!(bp.frq_count, 2);
    assert_eq!(bp.time_limit_minutes, Some(45));
    assert_eq!(bp.difficulty, Some(4));
    assert!(bp.must_include_figures);
    assert!(bp.exclude_recent);
    assert!(bp.title.is_ascii(), "exam title should stay ASCII for TeX safety: {}", bp.title);
}

#[test]
fn chunk_slice_keeps_image_blocks_in_markdown() {
    let doc = crate::models::ParsedDocument {
        markdown: String::new(),
        content_json: serde_json::json!([
            {"type": "text", "text": "Question 1", "page_idx": 0},
            {"type": "image", "img_path": "images/graph1.png", "img_caption": ["Velocity graph"], "page_idx": 0}
        ]),
        extract_dir: "/tmp".into(),
    };
    let sliced = crate::adapters::chunk::slice_pages(&doc, 0, 0);
    assert!(sliced.markdown.contains("Question 1"));
    assert!(sliced.markdown.contains("![Velocity graph](images/graph1.png)"));
}

// ---------- PR 3 flexible API, URL normalization, model discovery & dynamic embeddings ----------

#[test]
fn openai_url_normalization_handles_all_provider_formats() {
    use crate::adapters::embed::embeddings_url;
    use crate::http::{chat_completions_url, models_url, ollama_tags_url};

    assert_eq!(
        chat_completions_url("https://api.openai.com"),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        chat_completions_url("https://api.deepseek.com/v1"),
        "https://api.deepseek.com/v1/chat/completions"
    );
    assert_eq!(
        chat_completions_url("https://dashscope.aliyuncs.com/compatible-mode/v1/"),
        "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
    );
    assert_eq!(
        chat_completions_url("https://open.bigmodel.cn/api/paas/v4"),
        "https://open.bigmodel.cn/api/paas/v4/chat/completions"
    );
    assert_eq!(
        chat_completions_url("https://generativelanguage.googleapis.com/v1beta/openai"),
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
    );
    assert_eq!(
        chat_completions_url("http://127.0.0.1:1234/v1/chat/completions"),
        "http://127.0.0.1:1234/v1/chat/completions"
    );
    assert_eq!(
        models_url("http://127.0.0.1:1234/v1/chat/completions"),
        "http://127.0.0.1:1234/v1/models"
    );
    assert_eq!(
        embeddings_url("https://api.siliconflow.cn/v1"),
        "https://api.siliconflow.cn/v1/embeddings"
    );
    assert_eq!(
        ollama_tags_url("http://127.0.0.1:11434/v1"),
        "http://127.0.0.1:11434/api/tags"
    );
}

#[test]
fn custom_embedding_model_auto_detects_arbitrary_dimensions() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    let qid = insert_approved(&lib, "CALC_BC", "limit of sin(x)/x as x approaches 0", import_id);

    let mut server = mockito::Server::new();
    let custom_vec = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let mock = server
        .mock("POST", "/v1/embeddings")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(
            serde_json::json!({
                "data": [{"index": 0, "embedding": custom_vec}]
            })
            .to_string(),
        )
        .create();

    lib.put_setting("adapter_mode", "live").unwrap();
    lib.put_setting("embedding_endpoint", &format!("{}/v1", server.url()))
        .unwrap();
    lib.put_setting("embedding_model", "my-custom-gguf-embed")
        .unwrap();

    // Local mockito URL requires no key, and 6-dim vector should auto-adapt the vec0 table.
    crate::embed::embed_approved(&lib, &secrets).unwrap();
    mock.assert();
    assert_eq!(
        lib.get_setting("embedding_dimensions").unwrap().as_deref(),
        Some("6")
    );
    let stored = lib.load_question_embedding(qid).unwrap().unwrap();
    assert_eq!(stored.len(), 6);
}

#[test]
fn fetch_remote_models_supports_openai_and_ollama_fallback() {
    let mut openai = mockito::Server::new();
    let m1 = openai
        .mock("GET", "/v1/models")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"data":[{"id":"gpt-4o-mini"},{"id":"text-embedding-qwen3-embedding-4b"}]}"#)
        .create();
    let models = crate::services::fetch_remote_models(&openai.url(), None).unwrap();
    m1.assert();
    assert_eq!(models.len(), 2);
    assert!(models
        .iter()
        .any(|m| m.id == "text-embedding-qwen3-embedding-4b" && m.is_embedding));
    assert!(models.iter().any(|m| m.id == "gpt-4o-mini" && !m.is_embedding));

    let mut ollama = mockito::Server::new();
    let _m_404 = ollama.mock("GET", "/v1/models").with_status(404).create();
    let m_tags = ollama
        .mock("GET", "/api/tags")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"models":[{"name":"qwen2.5:7b"},{"name":"bge-m3:latest"}]}"#)
        .create();
    let ollama_models = crate::services::fetch_remote_models(&ollama.url(), None).unwrap();
    m_tags.assert();
    assert_eq!(ollama_models.len(), 2);
    assert!(ollama_models.iter().any(|m| m.id == "bge-m3:latest" && m.is_embedding));
}

#[test]
fn test_single_service_probes_embedding_dimensions_and_llm_models() {
    let mut server = mockito::Server::new();
    let _models_mock = server
        .mock("GET", "/v1/models")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"data":[{"id":"qwen2.5-14b"},{"id":"qwen3-embedding-4b"}]}"#)
        .create();
    let _embed_mock = server
        .mock("POST", "/v1/embeddings")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(
            serde_json::json!({
                "data": [{"index": 0, "embedding": vec![0.1f32; 2560]}]
            })
            .to_string(),
        )
        .create();

    let llm_res = crate::services::test_single_service(
        &crate::services::ServiceTestRequest {
            service: "llm".into(),
            endpoint: format!("{}/v1", server.url()),
            model: Some("qwen2.5-14b".into()),
            mineru_mode: None,
            api_key: None,
        },
        None,
    );
    assert_eq!(llm_res.light, "green", "{}", llm_res.friendly_message);
    assert_eq!(llm_res.detected_models.len(), 2);

    let embed_res = crate::services::test_single_service(
        &crate::services::ServiceTestRequest {
            service: "embedding".into(),
            endpoint: server.url(),
            model: Some("qwen3-embedding-4b".into()),
            mineru_mode: None,
            api_key: None,
        },
        None,
    );
    assert_eq!(embed_res.light, "green", "{}", embed_res.friendly_message);
    assert_eq!(embed_res.detected_dimensions, Some(2560));
}

#[test]
fn reindex_task_emits_progress_and_updates_vectors() {
    use crate::tasks::{TaskRegistry, TaskStatus, TaskType, VecSink};
    use std::sync::Arc;

    let (dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("seed", "pdf").unwrap();
    insert_approved(&lib, "CALC_BC", "derivative of cos(x)", import_id);
    insert_approved(&lib, "CALC_BC", "integral of sin(x)", import_id);
    drop(lib);

    let sink = Arc::new(VecSink::default());
    let reg = Arc::new(TaskRegistry::new(sink.clone()));
    reg.register_pending("idx_test", TaskType::IndexEmbed, 3);
    crate::tasks::reindex_task::run_reindex_task(
        dir.path().to_path_buf(),
        Arc::new(secrets),
        reg,
        "idx_test".into(),
    );
    let events = sink.events.lock().unwrap().clone();
    assert_eq!(events.last().unwrap().status, TaskStatus::Completed);
    let lib = Library::open(dir.path()).unwrap();
    assert_eq!(lib.embedding_count().unwrap(), 2);
}

#[test]
fn latex_renders_paren_bracket_math_markdown_and_html_tables_and_strips_leading_nums() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let sid = lib.subject_id_for_code("CALC_BC").unwrap();
    let exam_id = lib
        .create_exam("AP Calculus BC Practice Exam", Some(sid), "mixed", Some(45), None, None)
        .unwrap();
    let exam = lib.load_exam(exam_id).unwrap();

    // 1. `\(...\)` and `\[...\]` math delimiters must NOT be escaped as textbackslash
    let q1 = crate::latex::markdown_to_latex(
        r"A slope field for \(\frac{dy}{dx}=x+y\) is shown. Let \(y=f(x)\) with \[ \int_1^2 x f''(x)\,dx \].",
        &exam,
    );
    assert!(q1.contains(r"\(\frac{dy}{dx}=x+y\)"), "{q1}");
    assert!(q1.contains(r"\(y=f(x)\)"), "{q1}");
    assert!(q1.contains(r"\[ \int_1^2 x f''(x)\,dx \]"), "{q1}");
    assert!(!q1.contains("textbackslash"), "{q1}");

    // 2. Multi-line Markdown pipe table
    let md_tbl = crate::latex::markdown_to_latex(
        "| \\(x\\) | 1 | 2 | 3 | 4 |\n|---|---|---|---|---|\n| \\(f(x)\\) | -2 | 1 | 6 | 3 |\n| \\(f'(x)\\) | 2 | 4 | -1 | -4 |",
        &exam,
    );
    assert!(md_tbl.contains(r"\begin{tabular}{|c|c|c|c|c|}"), "{md_tbl}");
    assert!(md_tbl.contains(r"\rowcolor{apTableHeader} \(x\) & 1 & 2 & 3 & 4 \\"), "{md_tbl}");
    assert!(md_tbl.contains(r"\(f(x)\) & $-2$ & 1 & 6 & 3 \\"), "{md_tbl}");
    assert!(md_tbl.contains(r"\(f'(x)\) & 2 & 4 & $-1$ & $-4$ \\"), "{md_tbl}");

    // 3. Collapsed single-line Markdown pipe table (exact pattern from user's Q6 PDF)
    let collapsed = crate::latex::markdown_to_latex(
        "| \\(x\\) | 1 | 2 | 3 | 4 | |---|---|---|---|---| | \\(f(x)\\) | -2 | 1 | 6 | 3 | | \\(f'(x)\\) | 2 | 4 | -1 | -4 |",
        &exam,
    );
    assert!(collapsed.contains(r"\begin{tabular}{|c|c|c|c|c|}"), "{collapsed}");
    assert!(collapsed.contains(r"\(f'(x)\) & 2 & 4 & $-1$ & $-4$ \\"), "{collapsed}");
    assert!(!collapsed.contains("textbackslash"), "{collapsed}");

    // 4. HTML table from MinerU v4
    let html_tbl = crate::latex::markdown_to_latex(
        "<table><tr><th>$x$</th><th>0</th><th>2</th></tr><tr><td>$g(x)$</td><td>-3</td><td>5</td></tr></table>",
        &exam,
    );
    assert!(html_tbl.contains(r"\begin{tabular}{|c|c|c|}"), "{html_tbl}");
    assert!(html_tbl.contains(r"$g(x)$ & $-3$ & 5 \\"), "{html_tbl}");

    // 5. Strip duplicate leading source question number without breaking decimals
    assert_eq!(
        crate::latex::strip_leading_question_number("88. The function \\(f\\) has a continuous derivative."),
        "The function \\(f\\) has a continuous derivative."
    );
    assert_eq!(
        crate::latex::strip_leading_question_number("2.5 meters per second"),
        "2.5 meters per second"
    );
}

#[test]
fn real_exam_with_paren_math_and_table_compiles_cleanly_via_tectonic() {
    let (_dir, lib, secrets) = open_temp_lib();
    let import_id = lib.create_import("calc-bc-real", "pdf").unwrap();
    let sid = lib.subject_id_for_code("CALC_BC").unwrap();

    // Create a realistic square 800x800 slope-field-like PNG figure for Q1 stimulus
    let fig_dir = lib.root.join("assets").join("questions").join("stim-slope");
    std::fs::create_dir_all(&fig_dir).unwrap();
    let fig_rel = "assets/questions/stim-slope/slope.png";
    let fig_abs = lib.root.join(fig_rel);
    let mut img = image::RgbImage::from_pixel(800, 800, image::Rgb([255, 255, 255]));
    for p in 40..760 {
        img.put_pixel(400, p, image::Rgb([40, 40, 40]));
        img.put_pixel(p, 400, image::Rgb([40, 40, 40]));
    }
    for gx in 1..10 {
        for gy in 1..10 {
            let cx = gx * 80;
            let cy = gy * 80;
            for d in -14i32..=14 {
                let x = (cx as i32 + d).clamp(0, 799) as u32;
                let y = (cy as i32 - d / 2).clamp(0, 799) as u32;
                img.put_pixel(x, y, image::Rgb([30, 58, 95]));
            }
        }
    }
    img.save(&fig_abs).unwrap();

    let stim1_id = lib
        .insert_stimulus(
            sid,
            Some(r"Slope field for \(\frac{dy}{dx} = x + y\)"),
            "A slope field for \\(\\frac{dy}{dx}=x+y\\) is shown.\n\n![Slope field](placeholder)",
            Some("stim-slope"),
            import_id,
        )
        .unwrap();
    let fig_id = lib
        .upsert_image("slope-sha", fig_rel, "image/png", Some(800), Some(800), Some("Slope field"))
        .unwrap();
    lib.link_stimulus_image(stim1_id, fig_id, 0).unwrap();
    lib.conn
        .execute(
            "UPDATE stimulus_groups SET body_md = ?1 WHERE id = ?2",
            rusqlite::params![
                format!(
                    "A slope field for \\(\\frac{{dy}}{{dx}}=x+y\\) is shown.\n\n![Slope field](apforge://image/{fig_id})"
                ),
                stim1_id
            ],
        )
        .unwrap();

    let stim6_id = lib
        .insert_stimulus(
            sid,
            Some("Stimulus"),
            "| \\(x\\) | 1 | 2 | 3 | 4 | |---|---|---|---|---| | \\(f(x)\\) | -2 | 1 | 6 | 3 | | \\(f’(x)\\) | 2 | 4 | -1 | -4 |",
            Some("stim-tbl"),
            import_id,
        )
        .unwrap();

    let specs: Vec<(Option<i64>, &str, Vec<(&str, &str)>, &str, &str)> = vec![
        (
            Some(stim1_id),
            r"A slope field for the differential equation \(\frac{dy}{dx}=x+y\) is shown. The point is indicated in the figure. Let \(y=f(x)\) be the solution to the differential equation with initial condition \(f(2)=-1\). If \(f(3)\) is approximated by using Euler's method with two steps of equal size starting at \(x=2\), which of the following statements is true?",
            vec![
                ("A", r"\(f(3)\approx \frac{1}{2}\), and this value is an underapproximation of \(f(3)\)."),
                ("B", r"\(f(3)\approx \frac{1}{2}\), and this value is an overapproximation of \(f(3)\)."),
                ("C", r"\(f(3)\approx 0\), and this value is an underapproximation of \(f(3)\)."),
                ("D", r"\(f(3)\approx 0\), and this value is an overapproximation of \(f(3)\)."),
            ],
            "A",
            r"Using Euler's method with \(\Delta x = 0.5\): \(f(2.5)\approx -1 + 0.5(1) = -0.5\), then \(f(3)\approx -0.5 + 0.5(2) = 0.5\). Since \(\frac{d^2y}{dx^2}=1+x+y > 0\), the curve is concave up, giving an underapproximation.",
        ),
        (
            None,
            r"The number of students in a cafeteria is modeled by the function $P$ that satisfies the logistic differential equation $\frac{dP}{dt} = \frac{1}{2000}P(200 - P)$, where $t$ is the time in seconds and $P(0) = 25$. What is the greatest rate of change, in students per second, of the number of students in the cafeteria?",
            vec![("A", "5"), ("B", "25"), ("C", "100"), ("D", "200")],
            "A",
            r"Maximum rate occurs at half the carrying capacity $P = 100$: $\frac{1}{2000}(100)(100) = 5$.",
        ),
        (
            None,
            r"The function $N$ satisfies the logistic differential equation $\frac{dN}{dt} = \frac{N}{10}\left(1 - \frac{N}{850}\right)$, where $N(0) = 105$. Which of the following statements is false?",
            vec![
                ("A", r"$\lim_{t\to\infty} N(t) = 850$"),
                ("B", r"$\frac{dN}{dt}$ has a maximum value when $N = 105$"),
                ("C", r"$\frac{d^2N}{dt^2} = 0$ when $N = 425$"),
                ("D", r"When $N > 425$, $\frac{dN}{dt} > 0$ and $\frac{d^2N}{dt^2} < 0$"),
            ],
            "B",
            r"The maximum growth rate occurs at $N = \frac{850}{2} = 425$, not $N = 105$.",
        ),
        (
            None,
            r"Let $y = f(x)$ be the solution to the differential equation $\frac{dy}{dx} = x - y$ with initial condition $f(2) = 8$. What is the approximation for $f(3)$ obtained by using Euler's method with two steps of equal length, starting at $x = 2$?",
            vec![("A", "$2$"), ("B", r"$\frac{5}{2}$"), ("C", r"$\frac{15}{4}$"), ("D", r"$\frac{61}{4}$")],
            "C",
            r"With $\Delta x = 0.5$: $f(2.5) \approx 8 + 0.5(2-8) = 5$, then $f(3) \approx 5 + 0.5(2.5-5) = \frac{15}{4}$.",
        ),
        (
            None,
            r"If $\int_1^x f(t)\,dt = \frac{20x}{\sqrt{4x^2+21}} - 4$, then $\int_1^\infty f(t)\,dt$ is",
            vec![("A", "$6$"), ("B", "$1$"), ("C", "$-3$"), ("D", "$-4$"), ("E", "divergent")],
            "A",
            r"Taking $\lim_{x\to\infty} \frac{20x}{\sqrt{4x^2+21}} - 4 = \frac{20}{2} - 4 = 6$.",
        ),
        (
            Some(stim6_id),
            r"88. The function \(f\) has a continuous second derivative. The table above gives values of \(f\) and its derivative, \(f’\), at selected values of \(x\). What is the value of \(\int_1^2 x f”(x)\,dx\)?",
            vec![("A", "3"), ("B", "4"), ("C", "7"), ("D", "9")],
            "A",
            r"Integrate by parts with \(u=x\), \(dv=f''(x)\,dx\): \([x f'(x)]_1^2 - [f(x)]_1^2 = (8 - 2) - (1 - (-2)) = 3\).",
        ),
        (
            None,
            r"$\int \frac{3x+1}{x^2-4x+3}\,dx =$",
            vec![
                ("A", r"$-2\ln|x-3| + 5\ln|x-1| + C$"),
                ("B", r"$\frac{1}{5}\ln|x-3| - \frac{1}{2}\ln|x-1| + C$"),
                ("C", r"$\frac{1}{2}\ln|x-3| - \frac{1}{2}\ln|x-1| + C$"),
                ("D", r"$5\ln|x-3| - 2\ln|x-1| + C$"),
            ],
            "D",
            r"Partial fractions give $\frac{5}{x-3} - \frac{2}{x-1}$.",
        ),
        (
            None,
            r"$\int x^2 \sin x\,dx =$",
            vec![
                ("A", r"$-2x\cos x + \int x^2\cos x\,dx$"),
                ("B", r"$-x^2\cos x + 2\int x\cos x\,dx$"),
                ("C", r"$x^2\sin x + 2\int x\cos x\,dx$"),
                ("D", r"$-\frac{1}{3}x^3\cos x + C$"),
                ("E", r"$\frac{1}{3}x^3\sin x - x^2\cos x + C$"),
            ],
            "B",
            r"Apply integration by parts once with $u = x^2$ and $dv = \sin x\,dx$.",
        ),
    ];

    let exam_id = lib
        .create_exam(
            "AP Calculus BC Practice Exam",
            Some(sid),
            "ap_mcq",
            Some(45),
            Some("Section I is multiple choice. Choose the best answer for each question."),
            None,
        )
        .unwrap();

    for (idx, (stim_opt, stem, raw_choices, ans, expl)) in specs.into_iter().enumerate() {
        let choices: Vec<Choice> = raw_choices
            .into_iter()
            .map(|(k, t)| Choice {
                key: k.into(),
                text_md: t.into(),
            })
            .collect();
        let qid = lib
            .insert_question(NewQuestion {
                uuid: &format!("q-real-{}", idx + 1),
                subject_id: sid,
                stimulus_group_id: stim_opt,
                kind: "mcq",
                stem_md: stem,
                choices: &choices,
                answer_key: Some(ans),
                explanation_md: Some(expl),
                scoring_notes_md: None,
                unit: Some("7"),
                skill: None,
                difficulty: Some(3),
                calculator: None,
                status: "approved",
                import_id,
            })
            .unwrap();
        lib.add_exam_question(exam_id, qid, "Selected").unwrap();
    }

    let exam = lib.load_exam(exam_id).unwrap();
    let rendered = crate::latex::render_exam(&lib, &exam).unwrap();
    let tex = std::fs::read_to_string(&rendered.student_tex).unwrap();
    assert!(!tex.contains("CALC BC"), "should display full course name AP Calculus BC");
    assert!(!tex.contains("\\textbf{Stimulus}"), "should omit generic Stimulus heading");
    assert!(!tex.contains("88. The function"), "should strip duplicate source number 88.");
    assert!(tex.contains(r"\begin{tabular}{|c|c|c|c|c|}"), "should render table as LaTeX tabular");
    assert!(tex.contains(r"\(\frac{dy}{dx}=x+y\)"), "should preserve paren math");
    assert!(!tex.contains("textbackslash"), "no raw escaped LaTeX math: {tex}");

    let outcome = crate::compile::compile_exam(&lib, &secrets, exam_id).unwrap();
    assert_eq!(outcome.student.tectonic_status, "succeeded", "{:?}", outcome.student.log_text);
    assert_eq!(outcome.teacher.tectonic_status, "succeeded", "{:?}", outcome.teacher.log_text);

    if let Ok(dump_dir) = std::env::var("APFORGE_DUMP_PDF_DIR") {
        let out = std::path::PathBuf::from(dump_dir);
        let _ = std::fs::create_dir_all(&out);
        if let Some(rel) = outcome.student.pdf_rel_path {
            let _ = std::fs::copy(lib.root.join(rel), out.join("student.pdf"));
        }
        if let Some(rel) = outcome.teacher.pdf_rel_path {
            let _ = std::fs::copy(lib.root.join(rel), out.join("teacher.pdf"));
        }
        let _ = std::fs::copy(&rendered.student_tex, out.join("student.tex"));
    }
}

#[test]
fn cloud_mineru_v4_enables_ocr_vlm_formula_and_table() {
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let zip_bytes = {
        let zip_path = dir.path().join("cloud.zip");
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        zip.start_file("full.md", opts).unwrap();
        zip.write_all(b"87. (A) $2x$\n").unwrap();
        zip.start_file("content_list.json", opts).unwrap();
        zip.write_all(b"[]").unwrap();
        zip.finish().unwrap();
        std::fs::read(zip_path).unwrap()
    };

    let mut server = mockito::Server::new();
    let zip_url = format!("{}/result.zip", server.url());
    let apply = server
        .mock("POST", "/api/v4/file-urls/batch")
        .match_body(mockito::Matcher::AllOf(vec![
            mockito::Matcher::Regex(r#""is_ocr"\s*:\s*true"#.into()),
            mockito::Matcher::Regex(r#""model_version"\s*:\s*"vlm""#.into()),
            mockito::Matcher::Regex(r#""enable_formula"\s*:\s*true"#.into()),
            mockito::Matcher::Regex(r#""enable_table"\s*:\s*true"#.into()),
            mockito::Matcher::Regex(r#""language"\s*:\s*"en""#.into()),
        ]))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(format!(
            r#"{{"code":0,"msg":"ok","data":{{"batch_id":"b-ocr","file_urls":["{}/upload"]}}}}"#,
            server.url()
        ))
        .create();
    let upload = server.mock("PUT", "/upload").with_status(200).create();
    let poll = server
        .mock("GET", "/api/v4/extract-results/batch/b-ocr")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(format!(
            r#"{{"code":0,"data":{{"extract_result":[{{"file_name":"ap.pdf","state":"done","full_zip_url":"{zip_url}"}}]}}}}"#
        ))
        .create();
    let download = server
        .mock("GET", "/result.zip")
        .with_status(200)
        .with_body(zip_bytes)
        .create();

    let source = dir.path().join("ap.pdf");
    std::fs::write(&source, b"%PDF-ap").unwrap();
    let extract = dir.path().join("extract");
    let parsed = crate::adapters::mineru::parse_cloud_v4(&server.url(), "tok", &source, &extract).unwrap();
    assert!(parsed.markdown.contains("$2x$"));
    apply.assert();
    upload.assert();
    poll.assert();
    download.assert();
}

#[test]
fn empty_or_placeholder_choice_is_flagged_in_review_and_caught_by_qa() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let import_id = lib.create_import("ap-missing-choice", "pdf").unwrap();
    let sid = lib.subject_id_for_code("CALC_BC").unwrap();
    let qid = lib
        .insert_question(NewQuestion {
            uuid: "q-empty-choice",
            subject_id: sid,
            stimulus_group_id: None,
            kind: "mcq",
            stem_md: r"Let $f$ be differentiable. Which could be $f(x)$?",
            choices: &[
                Choice { key: "A".into(), text_md: "".into() },
                Choice { key: "B".into(), text_md: "$x^2$".into() },
                Choice { key: "C".into(), text_md: "[missing in source]".into() },
                Choice { key: "D".into(), text_md: "$e^{-x}$".into() },
            ],
            answer_key: Some("B"),
            explanation_md: None,
            scoring_notes_md: None,
            unit: Some("6"),
            skill: None,
            difficulty: Some(3),
            calculator: None,
            status: "needs_review",
            import_id,
        })
        .unwrap();

    let review_items = lib.review_items_for_import(import_id).unwrap();
    let flags = &review_items[0].question.flags;
    assert!(flags.iter().any(|f| f == "Missing choice A"), "flags={flags:?}");
    assert!(flags.iter().any(|f| f == "Missing choice C"), "flags={flags:?}");

    // Simulate an already-approved legacy question with an empty choice;
    // QA must catch and block silent blank PDF export.
    lib.conn
        .execute("UPDATE questions SET status = 'approved' WHERE id = ?1", [qid])
        .unwrap();
    let exam_id = lib
        .create_exam("Check Missing Choices", Some(sid), "ap_mcq", Some(45), None, None)
        .unwrap();
    lib.add_exam_question(exam_id, qid, "Selected").unwrap();
    let exam = lib.load_exam(exam_id).unwrap();
    let qa = crate::qa::run_qa(&lib, &exam).unwrap();
    assert!(!qa.ok, "QA must fail when a choice is empty/missing");
    assert!(
        qa.issues.iter().any(|i| i.code == "missing-choice" && i.question_id == Some(qid)),
        "issues={:?}",
        qa.issues
    );
}

#[test]
fn html_table_drops_empty_rows() {
    let (_dir, lib, _secrets) = open_temp_lib();
    let sid = lib.subject_id_for_code("CALC_BC").unwrap();
    let exam_id = lib.create_exam("Tbl", Some(sid), "mixed", None, None, None).unwrap();
    let exam = lib.load_exam(exam_id).unwrap();
    let tex = crate::latex::markdown_to_latex(
        "<table><tr><td>x</td><td>1</td><td>2</td></tr><tr><td></td><td></td><td></td></tr><tr><td>f(x)</td><td>-2</td><td>1</td></tr></table>",
        &exam,
    );
    assert!(tex.contains(r"\begin{tabular}{|c|c|c|}"), "{tex}");
    assert!(!tex.contains(" &  &  \\\\"), "blank row should be stripped: {tex}");
    assert!(tex.contains("f(x) & $-2$ & 1 \\\\"), "{tex}");
}
