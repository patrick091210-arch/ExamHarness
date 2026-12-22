pub mod errors;
pub mod event;
pub mod compose_task;
pub mod import_task;
pub mod reindex_task;
pub mod runtime;

pub use event::*;
pub use runtime::*;

#[cfg(test)]
mod fake_mineru;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use std::sync::Arc;
    use std::time::Duration;

    fn registry() -> (Arc<TaskRegistry>, Arc<VecSink>) {
        let sink = Arc::new(VecSink::default());
        (Arc::new(TaskRegistry::new(sink.clone())), sink)
    }

    #[test]
    fn progress_never_goes_backwards_and_seq_increases() {
        let (reg, sink) = registry();
        let token = reg.register("t1");
        let mut ctx = TaskContext::new("t1".into(), TaskType::ImportParse, 6, token, reg.clone());
        ctx.begin_stage(0, "upload", "上传文件", 0.0, 10.0, "开始上传");
        ctx.progress_items(5, 10, "MB", "一半");
        ctx.progress_items(2, 10, "MB", "回退应被夹住");
        let events = sink.events.lock().unwrap().clone();
        assert!(events.windows(2).all(|w| w[1].seq > w[0].seq));
        assert!(events.windows(2).all(|w| w[1].progress_pct + 0.001 >= w[0].progress_pct));
    }

    #[test]
    fn cancel_token_stops_at_checkpoint() {
        let (reg, _sink) = registry();
        let token = reg.register("t2");
        let ctx = TaskContext::new("t2".into(), TaskType::ImportParse, 6, token, reg.clone());
        assert!(ctx.checkpoint().is_ok());
        reg.cancel("t2");
        assert!(matches!(ctx.checkpoint(), Err(AppError::Cancelled)));
    }

    #[test]
    fn cleanup_guard_removes_tracked_files_unless_disarmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("partial");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("a.txt"), b"x").unwrap();
        {
            let mut guard = CleanupGuard::new();
            guard.track(path.clone());
        }
        assert!(!path.exists());

        let kept = dir.path().join("kept");
        std::fs::create_dir_all(&kept).unwrap();
        {
            let mut guard = CleanupGuard::new();
            guard.track(kept.clone());
            guard.disarm();
        }
        assert!(kept.exists());
    }

    #[test]
    fn failed_task_emits_recoverable_error_and_cleans_up() {
        let (reg, sink) = registry();
        let token = reg.register("t3");
        let mut ctx = TaskContext::new("t3".into(), TaskType::ImportParse, 6, token, reg);
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join("p");
        std::fs::create_dir_all(&partial).unwrap();
        ctx.cleanup.track(partial.clone());
        ctx.begin_stage(1, "recognize", "识别页面文字与图表", 10.0, 40.0, "识别中");
        ctx.fail(
            &AppError::msg("Add a MinerU API key in Settings › Accounts, or switch to Mock mode."),
            None,
        );
        let last = sink.events.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last.status, TaskStatus::Failed);
        assert_eq!(last.recoverable_error.unwrap().code, "mineru.key_missing");
        assert!(!partial.exists());
    }

    #[test]
    fn list_tasks_returns_latest_snapshot() {
        let (reg, _sink) = registry();
        let token = reg.register("t4");
        let mut ctx = TaskContext::new("t4".into(), TaskType::IndexEmbed, 3, token, reg.clone());
        ctx.begin_stage(0, "prepare", "检查需要更新的题目", 0.0, 10.0, "检查 4 道题");
        let snaps = reg.list();
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].latest.stage_id, "prepare");
    }

    #[test]
    fn classify_detects_lm_studio_port() {
        let err = AppError::msg("error sending request for url (http://127.0.0.1:1234/v1/models): connection refused");
        let rec = errors::classify(&err, None);
        assert!(rec.friendly_message.contains("LM Studio"));
        assert_eq!(rec.suggested_action.id, "recheck");
        let chat = AppError::msg(
            "error sending request for url (http://127.0.0.1:1234/v1/chat/completions)",
        );
        let rec = errors::classify(&chat, None);
        assert!(rec.friendly_message.contains("LM Studio"));
        let proxied = AppError::msg(
            "error sending request for url (http://127.0.0.1:18706/v1/chat/completions)",
        );
        let rec = errors::classify(&proxied, None);
        assert!(rec.friendly_message.contains("LM Studio"), "{}", rec.friendly_message);
        assert!(!rec.friendly_message.starts_with("服务 "));
        let unnamed = AppError::msg("error sending request for url (http://127.0.0.1:9/)");
        let rec = errors::classify(&unnamed, None);
        assert!(
            rec.friendly_message.contains("本机服务") || rec.friendly_message.contains("文档识别") || rec.friendly_message.contains("LM Studio"),
            "{}",
            rec.friendly_message
        );
    }

    #[test]
    fn mock_import_task_emits_six_stages_and_indexes() {
        let dir = tempfile::tempdir().unwrap();
        let lib = crate::db::Library::open(dir.path()).unwrap();
        crate::onboarding::init_default_library(&lib).unwrap();
        drop(lib);
        let source = dir.path().join("sample.pdf");
        std::fs::write(&source, b"%PDF-mock").unwrap();
        let sink = Arc::new(VecSink::default());
        let reg = Arc::new(TaskRegistry::new(sink.clone()));
        let secrets: Arc<dyn crate::keychain::SecretStore> =
            Arc::new(crate::keychain::MemoryKeychain::default());
        reg.register("imp_test");
        import_task::run_import_task(
            dir.path().to_path_buf(),
            secrets,
            source,
            reg,
            "imp_test".into(),
        );
        let events = sink.events.lock().unwrap().clone();
        let stages: Vec<_> = events.iter().map(|e| e.stage_id.clone()).collect();
        for id in ["upload", "recognize", "figures", "split", "index", "ready"] {
            assert!(stages.iter().any(|s| s == id), "missing stage {id}: {stages:?}");
        }
        let last = events.last().unwrap();
        assert_eq!(last.status, TaskStatus::Completed);
        assert!(last.summary.is_some());
        let lib = crate::db::Library::open(dir.path()).unwrap();
        let count: i64 = lib
            .conn
            .query_row("SELECT COUNT(*) FROM questions", [], |r| r.get(0))
            .unwrap();
        assert!(count > 0);
    }

    #[test]
    fn delete_question_warns_when_used_in_an_exam_and_restore_brings_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let lib = crate::db::Library::open(dir.path()).unwrap();
        crate::onboarding::init_default_library(&lib).unwrap();
        let secrets = crate::keychain::MemoryKeychain::default();
        let source = dir.path().join("sample.pdf");
        std::fs::write(&source, b"%PDF-mock").unwrap();
        let ctx = crate::ingest::IngestContext {
            lib: &lib,
            secrets: &secrets,
        };
        let import_id = crate::ingest::run_import(&ctx, &source, |_| {}).unwrap();
        let items = lib.review_items_for_import(import_id).unwrap();
        let qid = items[0].question.id;
        crate::ingest::approve_question(&lib, &secrets, qid).unwrap();
        let exam_id = lib
            .create_exam("Unit 3", None, "mixed", Some(45), None, None)
            .unwrap();
        lib.add_exam_question(exam_id, qid, "test").unwrap();
        let preview = crate::delete::preview_question(&lib, qid).unwrap();
        assert_eq!(preview.exams.len(), 1);
        let err = crate::delete::delete_question(&lib, qid, false).unwrap_err();
        assert!(err.to_string().contains("Unit 3"));
        let undo = crate::delete::delete_question(&lib, qid, true).unwrap();
        let status: String = lib
            .conn
            .query_row("SELECT status FROM questions WHERE id = ?1", [qid], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "archived");
        crate::delete::restore(&lib, &undo).unwrap();
        let status: String = lib
            .conn
            .query_row("SELECT status FROM questions WHERE id = ?1", [qid], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "approved");
    }

    #[test]
    fn mock_service_check_is_green_without_network() {
        let dir = tempfile::tempdir().unwrap();
        let lib = crate::db::Library::open(dir.path()).unwrap();
        crate::onboarding::init_default_library(&lib).unwrap();
        let secrets = crate::keychain::MemoryKeychain::default();
        let lights = crate::services::check_services(&lib, &secrets).unwrap();
        assert_eq!(lights.len(), 4);
        assert!(lights.iter().any(|l| l.service == "llm" && l.light == "green"));
    }

    #[test]
    fn closed_local_port_reports_lm_studio_not_running() {
        let dir = tempfile::tempdir().unwrap();
        let lib = crate::db::Library::open(dir.path()).unwrap();
        crate::onboarding::init_default_library(&lib).unwrap();
        lib.put_setting("adapter_mode", "live").unwrap();
        lib.put_setting("llm_endpoint", "http://127.0.0.1:1").unwrap();
        lib.put_setting("mineru_endpoint", "http://127.0.0.1:9").unwrap();
        lib.put_setting("embedding_endpoint", "http://127.0.0.1:9").unwrap();
        let secrets = crate::keychain::MemoryKeychain::default();
        let lights = crate::services::check_services(&lib, &secrets).unwrap();
        let llm = lights.iter().find(|l| l.service == "llm").unwrap();
        assert_eq!(llm.light, "red");
        assert!(llm.friendly_message.contains("LM Studio"), "{}", llm.friendly_message);
    }

    #[test]
    fn fake_mineru_reports_real_page_progress() {
        let server = fake_mineru::start();
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("paper.pdf");
        std::fs::write(&source, b"%PDF-1.4 fake").unwrap();
        let ticks = std::sync::Mutex::new(Vec::new());
        let parsed = crate::adapters::mineru::parse_cloud_v4_with(
            &server.base,
            "test-token",
            &source,
            &dir.path().join("out"),
            &mut |tick| ticks.lock().unwrap().push(tick),
            &|| false,
        )
        .expect("parse");
        assert!(parsed.markdown.contains("Question"));
        let ticks = ticks.into_inner().unwrap();
        assert!(
            ticks.iter().any(|t| t.extracted_pages == Some(2) && t.total_pages == Some(4)),
            "{ticks:?}"
        );
        assert!(ticks.iter().any(|t| t.state == "done"));
    }

    #[test]
    fn cancellable_sleep_returns_quickly_after_cancel() {
        let (reg, _sink) = registry();
        let token = reg.register("t5");
        let ctx = TaskContext::new("t5".into(), TaskType::ImportParse, 6, token, reg.clone());
        reg.cancel("t5");
        let start = std::time::Instant::now();
        let err = ctx.sleep_cancellable(Duration::from_secs(5));
        assert!(matches!(err, Err(AppError::Cancelled)));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
