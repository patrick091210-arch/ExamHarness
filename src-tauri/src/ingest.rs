use crate::adapters::llm::LiveSplitter;
use crate::adapters::mineru::{CloudMinerU, CustomMinerU};
use crate::adapters::mock::{MockMinerU, MockSplitter};
use crate::adapters::{MinerUParser, QuestionSplitter};
use crate::db::{Library, NewQuestion};
use crate::error::{AppError, AppResult};
use crate::images::{persist_question_images, persist_stimulus_images};
use crate::keychain::{llm_account, mineru_account, SecretStore};
use crate::models::{Choice, ImportProgress, QuestionEdit};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct IngestContext<'a> {
    pub lib: &'a Library,
    pub secrets: &'a dyn SecretStore,
}

pub fn source_kind_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "pdf" => "pdf",
        "tex" | "latex" => "latex",
        "csv" => "csv",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "tif" | "tiff" => "image",
        _ => {
            if path.is_dir() {
                "folder"
            } else {
                "pdf"
            }
        }
    }
}

pub fn run_import<F>(
    ctx: &IngestContext<'_>,
    source: &Path,
    mut on_progress: F,
) -> AppResult<i64>
where
    F: FnMut(ImportProgress),
{
    let source_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("import")
        .to_string();
    let import_id = ctx.lib.create_import(&source_name, source_kind_for(source))?;
    ctx.lib
        .set_import_status(import_id, "running", None, false)?;
    on_progress(ImportProgress {
        import_id,
        stage: "parse".into(),
        message: "Extracting Markdown and images".into(),
        current: 1,
        total: 4,
    });

    let work_dir = ctx
        .lib
        .root
        .join("imports")
        .join(import_id.to_string());
    std::fs::create_dir_all(&work_dir)?;

    let result: AppResult<i64> = (|| {
        let parser = build_parser(ctx)?;
        let parsed = parser.parse_file(source, &work_dir)?;
        on_progress(ImportProgress {
            import_id,
            stage: "split".into(),
            message: "Splitting atomic questions".into(),
            current: 2,
            total: 4,
        });
        let splitter = build_splitter(ctx)?;
        let split = splitter.split(&parsed)?;
        on_progress(ImportProgress {
            import_id,
            stage: "images".into(),
            message: "Copying figures into the library".into(),
            current: 3,
            total: 4,
        });
        persist_split(ctx.lib, import_id, Path::new(&parsed.extract_dir), &split)?;
        ctx.lib
            .set_import_status(import_id, "needs_review", None, true)?;
        on_progress(ImportProgress {
            import_id,
            stage: "review".into(),
            message: "Ready for review".into(),
            current: 4,
            total: 4,
        });
        Ok(import_id)
    })();

    if let Err(err) = &result {
        let _ = ctx
            .lib
            .set_import_status(
                import_id,
                "failed",
                Some(&crate::tasks::errors::classify(err, None).friendly_message),
                true,
            );
    }
    result
}

pub(crate) fn persist_split(
    lib: &Library,
    import_id: i64,
    extract_dir: &Path,
    split: &crate::models::SplitDocument,
) -> AppResult<()> {
    let mut stimulus_ids = std::collections::HashMap::new();
    for stim in &split.stimuli {
        let subject_id = lib.subject_id_for_code(
            split
                .questions
                .iter()
                .find(|q| q.stimulus_id.as_deref() == Some(stim.stimulus_id.as_str()))
                .map(|q| q.subject.as_str())
                .unwrap_or("CALC_BC"),
        )?;
        let owner = Uuid::new_v4().to_string();
        let clean_title = stim
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("stimulus"));
        let sid = lib.insert_stimulus(
            subject_id,
            clean_title,
            &stim.body_md,
            Some(&stim.stimulus_id),
            import_id,
        )?;
        let (rewritten, _) =
            persist_stimulus_images(lib, sid, &owner, extract_dir, &stim.body_md)?;
        lib.conn.execute(
            "UPDATE stimulus_groups SET body_md = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![rewritten, Library::now(), sid],
        )?;
        stimulus_ids.insert(stim.stimulus_id.clone(), sid);
    }

    for item in &split.questions {
        let uuid = Uuid::new_v4().to_string();
        let subject_id = lib.subject_id_for_code(&item.subject)?;
        let stimulus_group_id = item
            .stimulus_id
            .as_ref()
            .and_then(|id| stimulus_ids.get(id).copied());
        let choices: Vec<Choice> = item
            .choices
            .iter()
            .map(|c| Choice {
                key: c.key.clone(),
                text_md: c.text_md.clone(),
            })
            .collect();
        let cleaned_stem = crate::latex::strip_leading_question_number(&item.stem);
        let qid = lib.insert_question(NewQuestion {
            uuid: &uuid,
            subject_id,
            stimulus_group_id,
            kind: if item.kind == "frq" { "frq" } else { "mcq" },
            stem_md: cleaned_stem,
            choices: &choices,
            answer_key: item.answer.as_deref(),
            explanation_md: None,
            scoring_notes_md: item.scoring_notes.as_deref(),
            unit: item.unit.as_deref(),
            skill: item.ced_tags.first().map(|s| s.as_str()),
            difficulty: item.difficulty,
            calculator: None,
            status: "needs_review",
            import_id,
        })?;
        let mut tags = item.ced_tags.clone();
        lib.replace_tags(qid, &tags, item.source_year)?;
        let (rewritten, flags) =
            persist_question_images(lib, qid, &uuid, extract_dir, cleaned_stem, "stem")?;
        if rewritten != cleaned_stem {
            lib.conn.execute(
                "UPDATE questions SET stem_md = ?1, updated_at = ?2 WHERE id = ?3",
                rusqlite::params![rewritten, Library::now(), qid],
            )?;
        }
        if flags.iter().any(|f| f.starts_with("Low-resolution")) {
            tags.push("low-resolution".into());
            lib.replace_tags(qid, &tags, item.source_year)?;
        }
        if flags.iter().any(|f| f.starts_with("Missing")) {
            tags.push("missing-image".into());
            lib.replace_tags(qid, &tags, item.source_year)?;
        }
        let _ = flags;
    }
    Ok(())
}

pub fn save_edit(lib: &Library, edit: &QuestionEdit, extract_dir: Option<&Path>) -> AppResult<()> {
    lib.update_question(edit)?;
    lib.index_question_public(edit.id)?;
    if let Some(dir) = extract_dir {
        let q = lib.load_question(edit.id)?;
        let (rewritten, flags) =
            persist_question_images(lib, q.id, &q.uuid, dir, &edit.stem_md, "stem")?;
        if rewritten != edit.stem_md {
            lib.conn.execute(
                "UPDATE questions SET stem_md = ?1, updated_at = ?2 WHERE id = ?3",
                rusqlite::params![rewritten, crate::db::Library::now(), q.id],
            )?;
        }
        let mut tags = edit.tags.clone();
        tags.retain(|t| t != "missing-image" && t != "low-resolution");
        if flags.iter().any(|f| f.starts_with("Missing")) {
            tags.push("missing-image".into());
        }
        if flags.iter().any(|f| f.starts_with("Low-resolution")) {
            tags.push("low-resolution".into());
        }
        lib.replace_tags(q.id, &tags, edit.source_year)?;
    }
    if let Some(alt) = &edit.alt_text {
        for image in lib.load_question(edit.id)?.images {
            lib.conn.execute(
                "UPDATE images SET alt_text = ?1 WHERE id = ?2",
                rusqlite::params![alt, image.id],
            )?;
        }
    }
    Ok(())
}

pub fn approve_question(
    lib: &Library,
    secrets: &dyn SecretStore,
    question_id: i64,
) -> AppResult<()> {
    let item = lib.review_item(question_id)?;
    if item.question.images.iter().any(|i| i.missing)
        || item.question.tags.iter().any(|t| t == "missing-image")
        || item
            .stimulus
            .as_ref()
            .map(|s| s.images.iter().any(|i| i.missing))
            .unwrap_or(false)
    {
        return Err(AppError::msg(
            "This item still references a missing image. Fix the path or remove the figure before approving.",
        ));
    }
    lib.set_question_status(question_id, "approved")?;
    if let Some(import_id) = item.question.import_id {
        let remaining: i64 = lib.conn.query_row(
            "SELECT COUNT(*) FROM questions WHERE import_id = ?1 AND status = 'needs_review'",
            rusqlite::params![import_id],
            |row| row.get(0),
        )?;
        if remaining == 0 {
            lib.set_import_status(import_id, "done", None, true)?;
        }
    }
    crate::embed::embed_question(lib, secrets, question_id)?;
    Ok(())
}

pub(crate) fn build_parser_for(
    lib: &Library,
    secrets: &dyn crate::keychain::SecretStore,
) -> AppResult<Box<dyn MinerUParser>> {
    build_parser(&IngestContext { lib, secrets })
}

fn build_parser(ctx: &IngestContext<'_>) -> AppResult<Box<dyn MinerUParser>> {
    let mode = ctx
        .lib
        .get_setting("adapter_mode")?
        .unwrap_or_else(|| "mock".into());
    if mode == "mock" {
        return Ok(Box::new(MockMinerU::new()));
    }
    let mineru_mode = ctx
        .lib
        .get_setting("mineru_mode")?
        .unwrap_or_else(|| "cloud".into());
    let endpoint = ctx
        .lib
        .get_setting("mineru_endpoint")?
        .unwrap_or_else(|| "https://mineru.net".into());
    let token = ctx.secrets.get_secret(mineru_account())?.unwrap_or_default();
    if mineru_mode == "custom" {
        Ok(Box::new(CustomMinerU {
            endpoint,
            token: if token.is_empty() { None } else { Some(token) },
        }))
    } else {
        Ok(Box::new(CloudMinerU { endpoint, token }))
    }
}

fn build_splitter(ctx: &IngestContext<'_>) -> AppResult<Box<dyn QuestionSplitter>> {
    let mode = ctx
        .lib
        .get_setting("adapter_mode")?
        .unwrap_or_else(|| "mock".into());
    if mode == "mock" {
        return Ok(Box::new(MockSplitter));
    }
    Ok(Box::new(LiveSplitter {
        endpoint: ctx
            .lib
            .get_setting("llm_endpoint")?
            .unwrap_or_else(|| "https://api.openai.com".into()),
        model: ctx
            .lib
            .get_setting("llm_model")?
            .unwrap_or_else(|| "gpt-4o-mini".into()),
        api_key: ctx.secrets.get_secret(llm_account())?.unwrap_or_default(),
    }))
}

pub fn extract_dir_for(lib: &Library, import_id: i64) -> PathBuf {
    lib.root.join("imports").join(import_id.to_string())
}
