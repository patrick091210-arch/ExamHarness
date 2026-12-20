use crate::db::Library;
use crate::error::{AppError, AppResult};
use crate::models::*;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

impl Library {
    pub fn create_exam(
        &self,
        title: &str,
        subject_id: Option<i64>,
        template: &str,
        time_limit_minutes: Option<i64>,
        request_text: Option<&str>,
        blueprint: Option<&ExamBlueprint>,
    ) -> AppResult<i64> {
        let ts = Self::now();
        let uuid = Uuid::new_v4().to_string();
        let blueprint_json = blueprint.map(serde_json::to_string).transpose()?;
        self.conn.execute(
            "INSERT INTO exams(uuid, title, subject_id, status, template, time_limit_minutes, instructions_md,
                request_text, blueprint_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'draft', ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                uuid,
                title,
                subject_id,
                template,
                time_limit_minutes,
                default_instructions(template),
                request_text,
                blueprint_json,
                ts
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn save_exam_selection(
        &self,
        exam_id: i64,
        items: &[(i64, String, String)],
        coverage: &CoverageReport,
    ) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM exam_items WHERE exam_id = ?1", params![exam_id])?;
        self.conn
            .execute("DELETE FROM exam_sections WHERE exam_id = ?1", params![exam_id])?;
        let mut mcq_section = None;
        let mut frq_section = None;
        if items.iter().any(|(_, slot, _)| slot == "mcq") {
            self.conn.execute(
                "INSERT INTO exam_sections(exam_id, title, sort_order, kind) VALUES (?1, 'Section I', 0, 'mcq')",
                params![exam_id],
            )?;
            mcq_section = Some(self.conn.last_insert_rowid());
        }
        if items.iter().any(|(_, slot, _)| slot == "frq") {
            self.conn.execute(
                "INSERT INTO exam_sections(exam_id, title, sort_order, kind) VALUES (?1, 'Section II', 1, 'frq')",
                params![exam_id],
            )?;
            frq_section = Some(self.conn.last_insert_rowid());
        }
        for (index, (question_id, slot, reason)) in items.iter().enumerate() {
            let section_id = if slot == "frq" { frq_section } else { mcq_section };
            let points = if slot == "frq" { 9.0 } else { 1.0 };
            self.conn.execute(
                "INSERT INTO exam_items(exam_id, section_id, question_id, sort_order, points, reason, slot)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![exam_id, section_id, question_id, index as i64, points, reason, slot],
            )?;
        }
        self.conn.execute(
            "UPDATE exams SET coverage_json = ?1, status = 'draft', failing_question_id = NULL, updated_at = ?2 WHERE id = ?3",
            params![serde_json::to_string(coverage)?, Self::now(), exam_id],
        )?;
        Ok(())
    }

    pub fn set_exam_status(&self, exam_id: i64, status: &str, failing: Option<i64>) -> AppResult<()> {
        self.conn.execute(
            "UPDATE exams SET status = ?1, failing_question_id = ?2, updated_at = ?3 WHERE id = ?4",
            params![status, failing, Self::now(), exam_id],
        )?;
        Ok(())
    }

    pub fn load_exam(&self, exam_id: i64) -> AppResult<ExamRecord> {
        let mut exam = self.conn.query_row(
            "SELECT e.id, e.uuid, e.title, e.subject_id, s.code, e.status, e.template, e.time_limit_minutes,
                    e.instructions_md, e.request_text, e.blueprint_json, e.coverage_json, e.failing_question_id,
                    e.created_at, e.updated_at
             FROM exams e LEFT JOIN subjects s ON s.id = e.subject_id WHERE e.id = ?1",
            params![exam_id],
            |row| {
                let blueprint_json: Option<String> = row.get(10)?;
                let coverage_json: Option<String> = row.get(11)?;
                Ok(ExamRecord {
                    id: row.get(0)?,
                    uuid: row.get(1)?,
                    title: row.get(2)?,
                    subject_id: row.get(3)?,
                    subject_code: row.get(4)?,
                    status: row.get(5)?,
                    template: row.get(6)?,
                    time_limit_minutes: row.get(7)?,
                    instructions_md: row.get(8)?,
                    request_text: row.get(9)?,
                    blueprint: blueprint_json.and_then(|s| serde_json::from_str(&s).ok()),
                    coverage: coverage_json.and_then(|s| serde_json::from_str(&s).ok()),
                    failing_question_id: row.get(12)?,
                    created_at: row.get(13)?,
                    updated_at: row.get(14)?,
                    items: Vec::new(),
                })
            },
        )?;
        exam.items = self.exam_items(exam_id)?;
        Ok(exam)
    }

    pub fn exam_items(&self, exam_id: i64) -> AppResult<Vec<ExamItemRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, question_id, sort_order, points, reason, slot FROM exam_items
             WHERE exam_id = ?1 ORDER BY sort_order, id",
        )?;
        let rows = stmt.query_map(params![exam_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })?;
        let mut items = Vec::new();
        for row in rows {
            let (id, question_id, sort_order, points, reason, slot) = row?;
            let question = self.load_question(question_id)?;
            let stimulus = if let Some(sid) = question.stimulus_group_id {
                Some(self.load_stimulus(sid)?)
            } else {
                None
            };
            items.push(ExamItemRecord {
                id,
                question_id,
                sort_order,
                points,
                reason,
                slot,
                question,
                stimulus,
            });
        }
        Ok(items)
    }

    pub fn list_exams(&self) -> AppResult<Vec<ExamRecord>> {
        let mut stmt = self.conn.prepare("SELECT id FROM exams ORDER BY updated_at DESC, id DESC")?;
        let ids: Vec<i64> = stmt
            .query_map([], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        ids.into_iter().map(|id| self.load_exam(id)).collect()
    }

    pub fn reorder_exam(&self, exam_id: i64, question_ids: &[i64]) -> AppResult<()> {
        for (index, question_id) in question_ids.iter().enumerate() {
            self.conn.execute(
                "UPDATE exam_items SET sort_order = ?1 WHERE exam_id = ?2 AND question_id = ?3",
                params![index as i64, exam_id, question_id],
            )?;
        }
        self.conn.execute(
            "UPDATE exams SET status = 'draft', updated_at = ?1 WHERE id = ?2",
            params![Self::now(), exam_id],
        )?;
        Ok(())
    }

    pub fn add_exam_question(&self, exam_id: i64, question_id: i64, reason: &str) -> AppResult<()> {
        let question = self.load_question(question_id)?;
        if question.status != "approved" {
            return Err(AppError::msg("Only approved questions can be added to an exam."));
        }
        let exists: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM exam_items WHERE exam_id = ?1 AND question_id = ?2",
                params![exam_id, question_id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Ok(());
        }
        let next: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM exam_items WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )?;
        let slot = question.kind.clone();
        self.ensure_section(exam_id, &slot)?;
        let section_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM exam_sections WHERE exam_id = ?1 AND kind = ?2",
                params![exam_id, slot],
                |row| row.get(0),
            )
            .optional()?;
        let points = if slot == "frq" { 9.0 } else { 1.0 };
        self.conn.execute(
            "INSERT INTO exam_items(exam_id, section_id, question_id, sort_order, points, reason, slot)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![exam_id, section_id, question_id, next, points, reason, slot],
        )?;
        self.conn.execute(
            "UPDATE exams SET status = 'draft', updated_at = ?1 WHERE id = ?2",
            params![Self::now(), exam_id],
        )?;
        Ok(())
    }

    pub fn remove_exam_question(&self, exam_id: i64, question_id: i64) -> AppResult<()> {
        self.conn.execute(
            "DELETE FROM exam_items WHERE exam_id = ?1 AND question_id = ?2",
            params![exam_id, question_id],
        )?;
        self.conn.execute(
            "UPDATE exams SET status = 'draft', updated_at = ?1 WHERE id = ?2",
            params![Self::now(), exam_id],
        )?;
        Ok(())
    }

    pub fn replace_exam_question(
        &self,
        exam_id: i64,
        old_id: i64,
        new_id: i64,
        reason: &str,
    ) -> AppResult<()> {
        if old_id == new_id {
            return Ok(());
        }
        let question = self.load_question(new_id)?;
        self.ensure_section(exam_id, &question.kind)?;
        let section_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM exam_sections WHERE exam_id = ?1 AND kind = ?2",
                params![exam_id, question.kind],
                |row| row.get(0),
            )
            .optional()?;
        self.conn.execute(
            "UPDATE exam_items SET question_id = ?1, section_id = ?2, slot = ?3, reason = ?4
             WHERE exam_id = ?5 AND question_id = ?6",
            params![new_id, section_id, question.kind, reason, exam_id, old_id],
        )?;
        self.conn.execute(
            "UPDATE exams SET status = 'draft', updated_at = ?1 WHERE id = ?2",
            params![Self::now(), exam_id],
        )?;
        Ok(())
    }

    fn ensure_section(&self, exam_id: i64, kind: &str) -> AppResult<()> {
        let exists: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM exam_sections WHERE exam_id = ?1 AND kind = ?2",
                params![exam_id, kind],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            let title = if kind == "frq" { "Section II" } else { "Section I" };
            let order = if kind == "frq" { 1 } else { 0 };
            self.conn.execute(
                "INSERT INTO exam_sections(exam_id, title, sort_order, kind) VALUES (?1, ?2, ?3, ?4)",
                params![exam_id, title, order, kind],
            )?;
        }
        Ok(())
    }

    pub fn insert_compile(
        &self,
        exam_id: i64,
        status: &str,
        pdf_rel_path: Option<&str>,
        log_text: Option<&str>,
        variant: &str,
        engine: &str,
        failing_question_id: Option<i64>,
    ) -> AppResult<i64> {
        self.conn.execute(
            "INSERT INTO exam_compiles(exam_id, tectonic_status, pdf_rel_path, log_text, variant, engine, failing_question_id, compiled_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                exam_id,
                status,
                pdf_rel_path,
                log_text,
                variant,
                engine,
                failing_question_id,
                Self::now()
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn load_compile(&self, id: i64) -> AppResult<CompileRecord> {
        self.conn
            .query_row(
                "SELECT id, exam_id, tectonic_status, pdf_rel_path, log_text, variant, engine, failing_question_id, compiled_at
                 FROM exam_compiles WHERE id = ?1",
                params![id],
                |row| {
                    Ok(CompileRecord {
                        id: row.get(0)?,
                        exam_id: row.get(1)?,
                        tectonic_status: row.get(2)?,
                        pdf_rel_path: row.get(3)?,
                        log_text: row.get(4)?,
                        variant: row.get(5)?,
                        engine: row.get(6)?,
                        failing_question_id: row.get(7)?,
                        compiled_at: row.get(8)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    pub fn latest_compile(&self, exam_id: i64, variant: &str) -> AppResult<Option<CompileRecord>> {
        self.conn
            .query_row(
                "SELECT id FROM exam_compiles WHERE exam_id = ?1 AND variant = ?2 ORDER BY id DESC LIMIT 1",
                params![exam_id, variant],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
            .map(|id| self.load_compile(id))
            .transpose()
    }

    pub fn exam_history(&self) -> AppResult<Vec<HistoryRow>> {
        let exams = self.list_exams()?;
        let mut rows = Vec::new();
        for exam in exams {
            let student = self.latest_compile(exam.id, "student")?;
            let teacher = self.latest_compile(exam.id, "teacher")?;
            rows.push(HistoryRow {
                exam_id: exam.id,
                title: exam.title,
                status: exam.status,
                compiled_at: student.as_ref().map(|c| c.compiled_at.clone()),
                compile_status: student.as_ref().map(|c| c.tectonic_status.clone()),
                engine: student.as_ref().and_then(|c| c.engine.clone()),
                student_pdf: student.and_then(|c| c.pdf_rel_path),
                teacher_pdf: teacher.and_then(|c| c.pdf_rel_path),
            });
        }
        Ok(rows)
    }

    pub fn stimulus_siblings(&self, stimulus_group_id: i64) -> AppResult<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM questions WHERE stimulus_group_id = ?1 AND status = 'approved' ORDER BY id",
        )?;
        let ids = stmt
            .query_map(params![stimulus_group_id], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(ids)
    }
}

fn default_instructions(template: &str) -> &'static str {
    match template {
        "ap_frq" => "Section II is free response. Show your work.",
        "ap_mcq" => "Section I is multiple choice. Choose the best answer.",
        _ => "Section I is multiple choice. Section II is free response. A calculator policy is printed on each section.",
    }
}
