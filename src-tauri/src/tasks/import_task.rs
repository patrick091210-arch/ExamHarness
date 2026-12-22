use super::errors::action;
use super::event::{TaskStat, TaskSummary, TaskType};
use super::runtime::{open_task_library, TaskContext, TaskRegistry};
use crate::adapters::llm::LiveSplitter;
use crate::adapters::mock::MockSplitter;
use crate::adapters::QuestionSplitter;
use crate::db::Library;
use crate::error::{AppError, AppResult};
use crate::ingest::{build_parser_for, persist_split, source_kind_for};
use crate::keychain::SecretStore;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const STAGES: [(&str, &str, f32); 6] = [
    ("upload", "上传文件", 5.0),
    ("recognize", "识别页面文字与图表", 45.0),
    ("figures", "提取高清配图", 10.0),
    ("split", "AI 拆分为单道题目", 25.0),
    ("index", "建立智能搜索索引", 10.0),
    ("ready", "准备就绪", 5.0),
];

/// Optional per-step delay for demos and tests. Off unless the env var is set (D8).
pub fn mock_latency() -> Duration {
    std::env::var("APFORGE_MOCK_LATENCY_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::ZERO)
}

fn pause(ctx: &TaskContext) -> AppResult<()> {
    let delay = mock_latency();
    if delay.is_zero() {
        ctx.checkpoint()
    } else {
        ctx.sleep_cancellable(delay)
    }
}

fn stage_start(index: usize) -> f32 {
    STAGES.iter().take(index).map(|s| s.2).sum()
}

pub fn run_import_task(
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
    source: PathBuf,
    registry: Arc<TaskRegistry>,
    task_id: String,
) {
    run_import_task_with(root, secrets, source, registry, task_id, false);
}

pub fn run_import_task_with(
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
    source: PathBuf,
    registry: Arc<TaskRegistry>,
    task_id: String,
    force: bool,
) {
    let cancel = registry
        .cancel_token(&task_id)
        .unwrap_or_else(|| registry.register(&task_id));
    let mut ctx = TaskContext::new(task_id, TaskType::ImportParse, 6, cancel, registry);
    let mut import_id: Option<i64> = None;
    let mut service_hint: Option<&'static str> = None;

    let result = (|| -> AppResult<TaskSummary> {
        let lib = open_task_library(&root)?;
        run_stages(
            &lib,
            secrets.as_ref(),
            &source,
            &mut ctx,
            &mut import_id,
            force,
            &mut service_hint,
        )
    })();

    match result {
        Ok(summary) => ctx.complete("准备就绪", summary),
        Err(AppError::Cancelled) => {
            if let (Ok(lib), Some(id)) = (Library::open(&root), import_id) {
                let _ = discard_import(&lib, id);
            }
            ctx.cancelled("已取消导入，没有保存任何内容。");
        }
        Err(err) => {
            if let (Ok(lib), Some(id)) = (Library::open(&root), import_id) {
                let friendly = crate::tasks::errors::classify(&err, service_hint).friendly_message;
                let _ = lib.set_import_status(id, "failed", Some(&friendly), true);
            }
            ctx.fail(&err, service_hint);
        }
    }
}

fn run_stages(
    lib: &Library,
    secrets: &dyn SecretStore,
    source: &Path,
    ctx: &mut TaskContext,
    import_id_out: &mut Option<i64>,
    force: bool,
    service_hint: &mut Option<&'static str>,
) -> AppResult<TaskSummary> {
    ctx.checkpoint()?;
    if !source.exists() {
        return Err(AppError::msg(
            "This file could not be opened. Choose a PDF, LaTeX file, or image set.",
        ));
    }
    let source_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("import")
        .to_string();

    ctx.begin_stage(
        0,
        STAGES[0].0,
        STAGES[0].1,
        stage_start(0),
        STAGES[0].2,
        "正在读取文件",
    );
    pause(ctx)?;
    let bytes = std::fs::metadata(source)?.len();
    let mb = ((bytes + 1024 * 1024 - 1) / (1024 * 1024)).max(1) as u32;
    ctx.progress_items(mb, mb, "MB", &format!("已读取 {source_name}"));

    let hash = file_sha256(source)?;
    if !force {
        if let Some(existing) = find_import_by_hash(lib, &hash)? {
            return Err(AppError::msg(format!(
                "duplicate import {existing}"
            )));
        }
    }

    let import_id = lib.create_import(&source_name, source_kind_for(source))?;
    *import_id_out = Some(import_id);
    lib.set_import_status(import_id, "running", None, false)?;
    lib.conn.execute(
        "UPDATE imports SET source_sha256 = ?1 WHERE id = ?2",
        rusqlite::params![hash, import_id],
    )?;

    let partial = lib
        .root
        .join("imports")
        .join(format!(".partial-{}", ctx.id));
    std::fs::create_dir_all(&partial)?;
    ctx.cleanup.track(partial.clone());

    ctx.begin_stage(
        1,
        STAGES[1].0,
        STAGES[1].1,
        stage_start(1),
        STAGES[1].2,
        "正在识别页面文字与图表",
    );
    ctx.heartbeat("识别服务正在处理");
    pause(ctx)?;
    ctx.checkpoint()?;
    *service_hint = Some("mineru");
    let parser = build_parser_for(lib, secrets)?;
    let cancel_flag = ctx.cancel.clone();
    let recognize_started = std::time::Instant::now();
    // The parser calls back on this thread between polls, so each tick is
    // emitted immediately with the real page counts and elapsed time.
    let ctx_ptr = ctx as *mut TaskContext;
    let parsed = {
        let cancel = || cancel_flag.is_cancelled();
        let mut on_tick = |tick: crate::adapters::ParseTick| {
            // SAFETY: parse_file_with calls this on the same thread and does
            // not use ctx; the pointer is only used during that call.
            let ctx = unsafe { &mut *ctx_ptr };
            emit_parse_tick(ctx, &tick, recognize_started.elapsed().as_secs());
        };
        let wait_registry = ctx.registry.clone();
        let wait_id = ctx.id.clone();
        let wait_more = || wait_registry.take_wait_more(&wait_id);
        parser.parse_file_with_wait(source, &partial, &mut on_tick, &cancel, &wait_more)?
    };
    let pages = page_count(&parsed);
    ctx.progress_items(pages, pages.max(1), "页", &format!("识别完成，共 {pages} 页"));

    ctx.begin_stage(
        2,
        STAGES[2].0,
        STAGES[2].1,
        stage_start(2),
        STAGES[2].2,
        "正在提取高清配图",
    );
    let figures = count_images(&partial);
    let figure_total = figures.max(1);
    for i in 1..=figure_total {
        ctx.checkpoint()?;
        pause(ctx)?;
        let shown = i.min(figures.max(1));
        ctx.progress_items(
            shown,
            figure_total,
            "张图",
            &format!("第 {shown} / {figure_total} 张"),
        );
    }

    ctx.begin_stage(
        3,
        STAGES[3].0,
        STAGES[3].1,
        stage_start(3),
        STAGES[3].2,
        "正在拆分为单道题目",
    );
    pause(ctx)?;
    ctx.checkpoint()?;
    *service_hint = Some("lmstudio");
    let splitter = build_splitter_for(lib, secrets)?;
    let cancel_flag = ctx.cancel.clone();
    let ctx_ptr = ctx as *mut TaskContext;
    let split = {
        let cancel = || cancel_flag.is_cancelled();
        let mut on_chunk = |done: u32, total: u32, found: u32| {
            let ctx = unsafe { &mut *ctx_ptr };
            ctx.progress_items(
                done,
                total.max(1),
                "部分",
                &format!("已拆出 {found} 道题（第 {done} / {total} 部分）"),
            );
        };
        splitter.split_with(&parsed, &mut on_chunk, &cancel)?
    };
    let total_q = split.questions.len() as u32;
    ctx.progress_items(
        total_q,
        total_q.max(1),
        "道题",
        &format!("已拆出 {total_q} 道题"),
    );

    ctx.checkpoint()?;
    let tx = lib.conn.unchecked_transaction()?;
    persist_split(lib, import_id, Path::new(&parsed.extract_dir), &split)?;
    lib.set_import_status(import_id, "needs_review", None, true)?;
    tx.commit()?;

    let final_dir = lib.root.join("imports").join(import_id.to_string());
    if partial != final_dir {
        if final_dir.exists() {
            let _ = std::fs::remove_dir_all(&final_dir);
        }
        std::fs::rename(&partial, &final_dir)?;
    }
    if let Some(ext) = source.extension().and_then(|e| e.to_str()) {
        let _ = std::fs::copy(source, final_dir.join(format!("original.{ext}")));
    }
    ctx.cleanup.disarm();

    ctx.begin_stage(
        4,
        STAGES[4].0,
        STAGES[4].1,
        stage_start(4),
        STAGES[4].2,
        "正在建立智能搜索索引",
    );
    let items = lib.review_items_for_import(import_id)?;
    let n = items.len() as u32;
    // D2: index at import. embed_questions skips rows that are not approved, so
    // temporarily the hash check still runs and approved rows are embedded.
    // Unapproved rows are embedded by the same function after a small allowance.
    for (i, item) in items.iter().enumerate() {
        ctx.checkpoint()?;
        pause(ctx)?;
        *service_hint = Some("lmstudio");
        let _ = crate::embed::embed_question_any_status(lib, secrets, item.question.id);
        ctx.progress_items(
            (i + 1) as u32,
            n.max(1),
            "道题",
            &format!("{} / {n} 道题", i + 1),
        );
    }

    ctx.begin_stage(5, STAGES[5].0, STAGES[5].1, stage_start(5), STAGES[5].2, "准备就绪");
    let (clean, review, bad) = flag_counts(lib, import_id)?;
    Ok(TaskSummary {
        headline: format!("导入完成 · {total_q} 道题"),
        stats: vec![
            stat("页", pages, None),
            stat("题目", total_q, None),
            stat("正常", clean, Some("ok")),
            stat("建议核对", review, Some("review")),
            stat("图片异常", bad, Some("error")),
        ],
        next_actions: vec![action("start_review", "开始核对")],
    })
}

fn stat(label: &str, value: u32, tone: Option<&str>) -> TaskStat {
    TaskStat {
        label: label.into(),
        value: value.to_string(),
        tone: tone.map(|t| t.to_string()),
    }
}

fn emit_parse_tick(ctx: &mut TaskContext, tick: &crate::adapters::ParseTick, elapsed_secs: u64) {
    let waited = format!("已等待 {elapsed_secs} 秒");
    if tick.state == "uploading" {
        let done = tick.uploaded_bytes.unwrap_or(0);
        let total = tick.total_bytes.unwrap_or(1).max(1);
        let done_mb = done as f32 / (1024.0 * 1024.0);
        let total_mb = total as f32 / (1024.0 * 1024.0);
        let current = ((done * 1000) / total) as u32;
        ctx.progress_items(
            current.min(1000),
            1000,
            "‰",
            &format!("已上传 {done_mb:.1} / {total_mb:.1} MB"),
        );
        return;
    }
    if tick.state == "timeout" {
        ctx.pause_for_action(
            &AppError::msg("MinerU is still running. Try again, or use a local endpoint."),
            Some("mineru"),
        );
        return;
    }
    if tick.state == "stalled" {
        ctx.heartbeat(&format!("服务器仍在处理，已等待 {elapsed_secs} 秒"));
        return;
    }
    match (tick.extracted_pages, tick.total_pages) {
        (Some(done), Some(total)) if total > 0 => {
            ctx.progress_items(done, total, "页", &format!("第 {done} / {total} 页 · {waited}"));
        }
        _ => {
            let text = match tick.state.as_str() {
                "waiting-file" => "等待上传完成",
                "pending" => "识别服务正在排队",
                "converting" => "正在整理识别结果",
                "running" => "识别服务正在处理",
                other if !other.is_empty() => other,
                _ => "识别服务正在处理",
            };
            ctx.heartbeat(&format!("{text}，{waited}"));
        }
    }
}

fn page_count(parsed: &crate::models::ParsedDocument) -> u32 {
    parsed
        .content_json
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.get("page_idx").and_then(|p| p.as_u64()))
                .max()
                .map(|m| (m + 1) as u32)
                .unwrap_or(1)
        })
        .unwrap_or(1)
}

fn count_images(dir: &Path) -> u32 {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| {
                    matches!(
                        x.to_ascii_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "gif" | "webp"
                    )
                })
                .unwrap_or(false)
        })
        .count() as u32
}

fn flag_counts(lib: &Library, import_id: i64) -> AppResult<(u32, u32, u32)> {
    let items = lib.review_items_for_import(import_id)?;
    let mut clean = 0;
    let mut review = 0;
    let mut bad = 0;
    for item in items {
        let missing = item.question.images.iter().any(|i| i.missing)
            || item.question.tags.iter().any(|t| t == "missing-image");
        let needs_review = item.question.tags.iter().any(|t| t == "low-resolution")
            || item
                .question
                .answer_key
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty();
        if missing {
            bad += 1;
        } else if needs_review {
            review += 1;
        } else {
            clean += 1;
        }
    }
    Ok((clean, review, bad))
}

fn file_sha256(path: &Path) -> AppResult<String> {
    let bytes = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

fn find_import_by_hash(lib: &Library, hash: &str) -> AppResult<Option<i64>> {
    let mut stmt = lib.conn.prepare(
        "SELECT id FROM imports WHERE source_sha256 = ?1 AND status NOT IN ('failed') LIMIT 1",
    )?;
    let mut rows = stmt.query(rusqlite::params![hash])?;
    if let Some(row) = rows.next()? {
        Ok(Some(row.get(0)?))
    } else {
        Ok(None)
    }
}

fn discard_import(lib: &Library, import_id: i64) -> AppResult<()> {
    let tx = lib.conn.unchecked_transaction()?;
    let ids: Vec<i64> = {
        let mut stmt = tx.prepare("SELECT id FROM questions WHERE import_id = ?1")?;
        let rows = stmt.query_map(rusqlite::params![import_id], |r| r.get(0))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    for id in ids {
        let _ = tx.execute("DELETE FROM questions_fts WHERE rowid = ?1", rusqlite::params![id]);
        let _ = tx.execute(
            "DELETE FROM question_embeddings WHERE question_id = ?1",
            rusqlite::params![id],
        );
        tx.execute("DELETE FROM questions WHERE id = ?1", rusqlite::params![id])?;
    }
    tx.execute(
        "DELETE FROM stimulus_groups WHERE import_id = ?1",
        rusqlite::params![import_id],
    )?;
    tx.execute("DELETE FROM imports WHERE id = ?1", rusqlite::params![import_id])?;
    tx.commit()?;
    let dir = lib.root.join("imports").join(import_id.to_string());
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

fn build_splitter_for(
    lib: &Library,
    secrets: &dyn SecretStore,
) -> AppResult<Box<dyn QuestionSplitter>> {
    let mode = lib
        .get_setting("adapter_mode")?
        .unwrap_or_else(|| "mock".into());
    if mode == "mock" {
        return Ok(Box::new(MockSplitter));
    }
    Ok(Box::new(LiveSplitter {
        endpoint: lib
            .get_setting("llm_endpoint")?
            .unwrap_or_else(|| "https://api.openai.com".into()),
        model: lib
            .get_setting("llm_model")?
            .unwrap_or_else(|| "gpt-4o-mini".into()),
        api_key: secrets
            .get_secret(crate::keychain::llm_account())?
            .unwrap_or_default(),
    }))
}
