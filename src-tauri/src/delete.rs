use crate::db::Library;
use crate::error::{AppError, AppResult};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct ExamUse {
    pub exam_id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeletePreview {
    pub question_ids: Vec<i64>,
    pub exams: Vec<ExamUse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteUndo {
    pub question_ids: Vec<i64>,
    pub previous_status: Vec<(i64, String)>,
    pub import_id: Option<i64>,
    pub import_status: Option<String>,
}

pub fn preview_question(lib: &Library, question_id: i64) -> AppResult<DeletePreview> {
    Ok(DeletePreview {
        question_ids: vec![question_id],
        exams: exams_using(lib, &[question_id])?,
    })
}

pub fn preview_import(lib: &Library, import_id: i64) -> AppResult<DeletePreview> {
    let ids = question_ids_for_import(lib, import_id)?;
    Ok(DeletePreview {
        exams: exams_using(lib, &ids)?,
        question_ids: ids,
    })
}

/// Soft-delete: archive the question and drop it from search indexes.
/// If it is used by a saved exam and `force` is false, return the exam list
/// without changing anything so the UI can warn.
pub fn delete_question(lib: &Library, question_id: i64, force: bool) -> AppResult<DeleteUndo> {
    let preview = preview_question(lib, question_id)?;
    if !preview.exams.is_empty() && !force {
        return Err(AppError::msg(exam_warning(&preview.exams)));
    }
    let status: String = lib.conn.query_row(
        "SELECT status FROM questions WHERE id = ?1",
        params![question_id],
        |r| r.get(0),
    )?;
    if force {
        lib.conn.execute(
            "DELETE FROM exam_items WHERE question_id = ?1",
            params![question_id],
        )?;
    }
    lib.set_question_status(question_id, "archived")?;
    drop_indexes(lib, question_id)?;
    Ok(DeleteUndo {
        question_ids: vec![question_id],
        previous_status: vec![(question_id, status)],
        import_id: None,
        import_status: None,
    })
}

pub fn delete_import(lib: &Library, import_id: i64, force: bool) -> AppResult<DeleteUndo> {
    let preview = preview_import(lib, import_id)?;
    if !preview.exams.is_empty() && !force {
        return Err(AppError::msg(exam_warning(&preview.exams)));
    }
    let import_status: String = lib.conn.query_row(
        "SELECT status FROM imports WHERE id = ?1",
        params![import_id],
        |r| r.get(0),
    )?;
    let mut previous = Vec::new();
    for id in &preview.question_ids {
        let status: String = lib.conn.query_row(
            "SELECT status FROM questions WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        previous.push((*id, status));
        if force {
            lib.conn
                .execute("DELETE FROM exam_items WHERE question_id = ?1", params![id])?;
        }
        lib.set_question_status(*id, "archived")?;
        drop_indexes(lib, *id)?;
    }
    lib.set_import_status(import_id, "failed", Some("deleted"), true)?;
    Ok(DeleteUndo {
        question_ids: preview.question_ids,
        previous_status: previous,
        import_id: Some(import_id),
        import_status: Some(import_status),
    })
}

pub fn restore(lib: &Library, undo: &DeleteUndo) -> AppResult<()> {
    for (id, status) in &undo.previous_status {
        lib.set_question_status(*id, status)?;
        lib.index_question_public(*id)?;
    }
    if let (Some(import_id), Some(status)) = (undo.import_id, undo.import_status.as_deref()) {
        lib.set_import_status(import_id, status, None, false)?;
    }
    Ok(())
}

fn drop_indexes(lib: &Library, question_id: i64) -> AppResult<()> {
    let _ = lib
        .conn
        .execute("DELETE FROM questions_fts WHERE rowid = ?1", params![question_id]);
    let _ = lib.conn.execute(
        "DELETE FROM question_embeddings WHERE question_id = ?1",
        params![question_id],
    );
    let _ = lib.conn.execute(
        "DELETE FROM question_embedding_meta WHERE question_id = ?1",
        params![question_id],
    );
    Ok(())
}

fn question_ids_for_import(lib: &Library, import_id: i64) -> AppResult<Vec<i64>> {
    let mut stmt = lib
        .conn
        .prepare("SELECT id FROM questions WHERE import_id = ?1 AND status != 'archived'")?;
    let rows = stmt.query_map(params![import_id], |r| r.get(0))?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

fn exams_using(lib: &Library, ids: &[i64]) -> AppResult<Vec<ExamUse>> {
    let mut out = Vec::new();
    for id in ids {
        let mut stmt = lib.conn.prepare(
            "SELECT e.id, e.title FROM exam_items i JOIN exams e ON e.id = i.exam_id WHERE i.question_id = ?1",
        )?;
        let rows = stmt.query_map(params![id], |r| {
            Ok(ExamUse {
                exam_id: r.get(0)?,
                title: r.get(1)?,
            })
        })?;
        for row in rows.flatten() {
            if !out.iter().any(|e: &ExamUse| e.exam_id == row.exam_id) {
                out.push(row);
            }
        }
    }
    Ok(out)
}

fn exam_warning(exams: &[ExamUse]) -> String {
    let names = exams
        .iter()
        .map(|e| e.title.as_str())
        .collect::<Vec<_>>()
        .join("、");
    format!("这道题正在这些试卷里使用：{names}。删除后这些试卷会缺题。")
}
