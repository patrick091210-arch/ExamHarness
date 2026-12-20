use crate::error::{AppError, AppResult};
use crate::models::*;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

const SCHEMA: &str = include_str!("schema.sql");

pub struct Library {
    pub root: PathBuf,
    pub conn: Connection,
}

impl Library {
    pub fn open(root: impl AsRef<Path>) -> AppResult<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(root.join("assets").join("questions"))?;
        register_vec()?;
        let db_path = root.join("library.sqlite");
        let conn = Connection::open(db_path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        conn.execute_batch(SCHEMA)?;
        ensure_vec_table(&conn)?;
        let lib = Self { root, conn };
        lib.migrate()?;
        lib.seed()?;
        Ok(lib)
    }

    fn migrate(&self) -> AppResult<()> {
        let applied: Option<i64> = self
            .conn
            .query_row(
                "SELECT MAX(version) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        if applied.unwrap_or(0) < 1 {
            self.conn.execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES (1, ?1)",
                params![now()],
            )?;
        }
        Ok(())
    }

    fn seed(&self) -> AppResult<()> {
        let subjects = [
            ("CALC_AB", "AP Calculus AB"),
            ("CALC_BC", "AP Calculus BC"),
            ("PHYSICS_C_MECH", "AP Physics C: Mechanics"),
            ("PHYSICS_C_EM", "AP Physics C: Electricity and Magnetism"),
            ("PHYSICS_1", "AP Physics 1"),
            ("CHEM", "AP Chemistry"),
            ("BIO", "AP Biology"),
            ("US_HISTORY", "AP United States History"),
            ("ENG_LANG", "AP English Language"),
            ("STATS", "AP Statistics"),
        ];
        for (code, name) in subjects {
            self.conn.execute(
                "INSERT OR IGNORE INTO subjects(code, name) VALUES (?1, ?2)",
                params![code, name],
            )?;
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO embedding_models(id, name, dimensions, provider, created_at)
             VALUES (1, 'MiniLM local', 384, 'local', ?1)",
            params![now()],
        )?;
        self.put_setting_if_absent("adapter_mode", "mock")?;
        self.put_setting_if_absent("mineru_mode", "cloud")?;
        self.put_setting_if_absent("mineru_endpoint", "https://mineru.net")?;
        self.put_setting_if_absent("llm_endpoint", "https://api.openai.com")?;
        self.put_setting_if_absent("llm_model", "gpt-4o-mini")?;
        self.put_setting_if_absent("default_subject_id", "2")?;
        self.put_setting_if_absent("preview_zoom", "1.0")?;
        self.put_setting_if_absent("tectonic_timeout_sec", "120")?;
        self.put_setting_if_absent("search_mode", "hybrid")?;
        self.put_setting_if_absent("inspector_visible", "1")?;
        self.put_setting_if_absent("sidebar_visible", "1")?;
        Ok(())
    }

    pub fn now() -> String {
        now()
    }

    pub fn subjects(&self) -> AppResult<Vec<Subject>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, code, name FROM subjects ORDER BY name")?;
        let rows = stmt.query_map([], |row| {
            Ok(Subject {
                id: row.get(0)?,
                code: row.get(1)?,
                name: row.get(2)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn subject_id_for_code(&self, code: &str) -> AppResult<i64> {
        self.conn
            .query_row(
                "SELECT id FROM subjects WHERE code = ?1",
                params![code],
                |row| row.get(0),
            )
            .or_else(|_| {
                self.conn.query_row(
                    "SELECT id FROM subjects WHERE code = 'CALC_BC'",
                    [],
                    |row| row.get(0),
                )
            })
            .map_err(Into::into)
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        reject_secret_key(key)?;
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn put_setting(&self, key: &str, value: &str) -> AppResult<()> {
        reject_secret_key(key)?;
        self.conn.execute(
            "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now()],
        )?;
        Ok(())
    }

    fn put_setting_if_absent(&self, key: &str, value: &str) -> AppResult<()> {
        reject_secret_key(key)?;
        self.conn.execute(
            "INSERT OR IGNORE INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)",
            params![key, value, now()],
        )?;
        Ok(())
    }

    pub fn upsert_secret_ref(&self, name: &str, account: &str) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO secret_refs(name, keychain_account, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(name) DO UPDATE SET keychain_account = excluded.keychain_account, updated_at = excluded.updated_at",
            params![name, account, now()],
        )?;
        Ok(())
    }

    pub fn delete_secret_ref(&self, name: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM secret_refs WHERE name = ?1", params![name])?;
        Ok(())
    }

    pub fn secret_ref(&self, name: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT keychain_account FROM secret_refs WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn create_import(&self, source_name: &str, source_kind: &str) -> AppResult<i64> {
        self.conn.execute(
            "INSERT INTO imports(source_name, source_kind, status, created_at)
             VALUES (?1, ?2, 'queued', ?3)",
            params![source_name, source_kind, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_import_status(
        &self,
        id: i64,
        status: &str,
        error_text: Option<&str>,
        finished: bool,
    ) -> AppResult<()> {
        self.conn.execute(
            "UPDATE imports SET status = ?1, error_text = ?2, finished_at = CASE WHEN ?3 THEN ?4 ELSE finished_at END WHERE id = ?5",
            params![status, error_text, finished, now(), id],
        )?;
        Ok(())
    }

    pub fn list_imports(&self) -> AppResult<Vec<ImportRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, source_name, source_kind, status, error_text, created_at, finished_at
             FROM imports ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ImportRecord {
                id: row.get(0)?,
                source_name: row.get(1)?,
                source_kind: row.get(2)?,
                status: row.get(3)?,
                error_text: row.get(4)?,
                created_at: row.get(5)?,
                finished_at: row.get(6)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn insert_stimulus(
        &self,
        subject_id: i64,
        title: Option<&str>,
        body_md: &str,
        source_label: Option<&str>,
        import_id: i64,
    ) -> AppResult<i64> {
        let ts = now();
        self.conn.execute(
            "INSERT INTO stimulus_groups(subject_id, title, body_md, source_label, import_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![subject_id, title, body_md, source_label, import_id, ts],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "INSERT INTO stimulus_fts(rowid, title, body_md, source_label) VALUES (?1, ?2, ?3, ?4)",
            params![id, title.unwrap_or(""), body_md, source_label.unwrap_or("")],
        )?;
        Ok(id)
    }

    pub fn insert_question(&self, q: NewQuestion<'_>) -> AppResult<i64> {
        let ts = now();
        let choices_json = serde_json::to_string(&q.choices)?;
        self.conn.execute(
            "INSERT INTO questions(uuid, subject_id, stimulus_group_id, kind, stem_md, choices_json, answer_key,
                explanation_md, scoring_notes_md, unit, skill, difficulty, calculator, status, import_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)",
            params![
                q.uuid,
                q.subject_id,
                q.stimulus_group_id,
                q.kind,
                q.stem_md,
                if q.kind == "frq" { None::<String> } else { Some(choices_json.clone()) },
                q.answer_key,
                q.explanation_md,
                q.scoring_notes_md,
                q.unit,
                q.skill,
                q.difficulty,
                q.calculator,
                q.status,
                q.import_id,
                ts
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.index_question(id)?;
        Ok(id)
    }

    pub fn update_question(&self, edit: &QuestionEdit) -> AppResult<()> {
        let choices_json = serde_json::to_string(&edit.choices)?;
        self.conn.execute(
            "UPDATE questions SET subject_id=?1, kind=?2, stem_md=?3, choices_json=?4, answer_key=?5,
                scoring_notes_md=?6, unit=?7, skill=?8, difficulty=?9, updated_at=?10
             WHERE id=?11",
            params![
                edit.subject_id,
                edit.kind,
                edit.stem_md,
                if edit.kind == "frq" {
                    None::<String>
                } else {
                    Some(choices_json)
                },
                edit.answer_key,
                edit.scoring_notes_md,
                edit.unit,
                edit.skill,
                edit.difficulty,
                now(),
                edit.id
            ],
        )?;
        self.replace_tags(edit.id, &edit.tags, edit.source_year)?;
        self.index_question(edit.id)?;
        Ok(())
    }

    pub fn set_question_status(&self, id: i64, status: &str) -> AppResult<()> {
        self.conn.execute(
            "UPDATE questions SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status, now(), id],
        )?;
        Ok(())
    }

    pub fn replace_tags(&self, question_id: i64, tags: &[String], source_year: Option<i64>) -> AppResult<()> {
        self.conn.execute(
            "DELETE FROM question_tags WHERE question_id = ?1",
            params![question_id],
        )?;
        let mut all = tags.to_vec();
        if let Some(year) = source_year {
            all.push(format!("year:{year}"));
        }
        for tag in all {
            let name = tag.trim();
            if name.is_empty() {
                continue;
            }
            self.conn
                .execute("INSERT OR IGNORE INTO tags(name) VALUES (?1)", params![name])?;
            let tag_id: i64 = self.conn.query_row(
                "SELECT id FROM tags WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )?;
            self.conn.execute(
                "INSERT OR IGNORE INTO question_tags(question_id, tag_id) VALUES (?1, ?2)",
                params![question_id, tag_id],
            )?;
        }
        self.index_question(question_id)?;
        Ok(())
    }

    pub fn upsert_image(
        &self,
        sha256: &str,
        rel_path: &str,
        mime: &str,
        width: Option<i64>,
        height: Option<i64>,
        alt_text: Option<&str>,
    ) -> AppResult<i64> {
        if let Some(id) = self
            .conn
            .query_row(
                "SELECT id FROM images WHERE sha256 = ?1",
                params![sha256],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        {
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO images(sha256, rel_path, mime, width, height, alt_text, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![sha256, rel_path, mime, width, height, alt_text, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn link_question_image(
        &self,
        question_id: i64,
        image_id: i64,
        role: &str,
        sort_order: i64,
    ) -> AppResult<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO question_images(question_id, image_id, role, sort_order)
             VALUES (?1, ?2, ?3, ?4)",
            params![question_id, image_id, role, sort_order],
        )?;
        Ok(())
    }

    pub fn link_stimulus_image(
        &self,
        stimulus_group_id: i64,
        image_id: i64,
        sort_order: i64,
    ) -> AppResult<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO stimulus_images(stimulus_group_id, image_id, sort_order)
             VALUES (?1, ?2, ?3)",
            params![stimulus_group_id, image_id, sort_order],
        )?;
        Ok(())
    }

    pub fn clear_question_images(&self, question_id: i64) -> AppResult<()> {
        self.conn.execute(
            "DELETE FROM question_images WHERE question_id = ?1",
            params![question_id],
        )?;
        Ok(())
    }

    pub fn review_queue(&self) -> AppResult<Vec<ImportQueue>> {
        let imports = self.list_imports()?;
        let mut out = Vec::new();
        for import in imports {
            let items = self.review_items_for_import(import.id)?;
            out.push(ImportQueue { import, items });
        }
        Ok(out)
    }

    pub fn review_items_for_import(&self, import_id: i64) -> AppResult<Vec<ReviewItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM questions WHERE import_id = ?1 ORDER BY id",
        )?;
        let ids: Vec<i64> = stmt
            .query_map(params![import_id], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        let mut items = Vec::new();
        for id in ids {
            items.push(self.review_item(id)?);
        }
        Ok(items)
    }

    pub fn review_item(&self, question_id: i64) -> AppResult<ReviewItem> {
        let question = self.load_question(question_id)?;
        let stimulus = if let Some(sid) = question.stimulus_group_id {
            Some(self.load_stimulus(sid)?)
        } else {
            None
        };
        Ok(ReviewItem { question, stimulus })
    }

    pub fn approved_questions(&self) -> AppResult<Vec<QuestionRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM questions WHERE status = 'approved' ORDER BY id DESC")?;
        let ids: Vec<i64> = stmt
            .query_map([], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        ids.into_iter().map(|id| self.load_question(id)).collect()
    }

    pub fn load_question(&self, id: i64) -> AppResult<QuestionRecord> {
        let mut q = self.conn.query_row(
            "SELECT q.id, q.uuid, q.subject_id, s.code, q.stimulus_group_id, q.kind, q.stem_md, q.choices_json,
                    q.answer_key, q.explanation_md, q.scoring_notes_md, q.unit, q.skill, q.difficulty, q.calculator,
                    q.status, q.import_id
             FROM questions q JOIN subjects s ON s.id = q.subject_id WHERE q.id = ?1",
            params![id],
            |row| {
                let choices_json: Option<String> = row.get(7)?;
                let choices = choices_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                Ok(QuestionRecord {
                    id: row.get(0)?,
                    uuid: row.get(1)?,
                    subject_id: row.get(2)?,
                    subject_code: row.get(3)?,
                    stimulus_group_id: row.get(4)?,
                    kind: row.get(5)?,
                    stem_md: row.get(6)?,
                    choices,
                    answer_key: row.get(8)?,
                    explanation_md: row.get(9)?,
                    scoring_notes_md: row.get(10)?,
                    unit: row.get(11)?,
                    skill: row.get(12)?,
                    difficulty: row.get(13)?,
                    calculator: row.get(14)?,
                    status: row.get(15)?,
                    import_id: row.get(16)?,
                    tags: Vec::new(),
                    source_year: None,
                    images: Vec::new(),
                    flags: Vec::new(),
                })
            },
        )?;
        q.tags = self.tags_for(id)?;
        q.source_year = q.tags.iter().find_map(|t| t.strip_prefix("year:").and_then(|y| y.parse().ok()));
        q.tags.retain(|t| !t.starts_with("year:"));
        q.images = self.images_for_question(id)?;
        q.flags = flags_for(&q);
        Ok(q)
    }

    pub fn load_stimulus(&self, id: i64) -> AppResult<StimulusGroup> {
        let mut stim = self.conn.query_row(
            "SELECT id, subject_id, title, body_md, source_label, import_id FROM stimulus_groups WHERE id = ?1",
            params![id],
            |row| {
                Ok(StimulusGroup {
                    id: row.get(0)?,
                    subject_id: row.get(1)?,
                    title: row.get(2)?,
                    body_md: row.get(3)?,
                    source_label: row.get(4)?,
                    import_id: row.get(5)?,
                    images: Vec::new(),
                })
            },
        )?;
        stim.images = self.images_for_stimulus(id)?;
        Ok(stim)
    }

    fn tags_for(&self, question_id: i64) -> AppResult<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name FROM tags t JOIN question_tags qt ON qt.tag_id = t.id WHERE qt.question_id = ?1 ORDER BY t.name",
        )?;
        let rows = stmt.query_map(params![question_id], |row| row.get(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    fn images_for_question(&self, question_id: i64) -> AppResult<Vec<ImageAsset>> {
        self.load_images(
            "SELECT i.id, i.sha256, i.rel_path, i.mime, i.width, i.height, i.alt_text
             FROM images i JOIN question_images qi ON qi.image_id = i.id
             WHERE qi.question_id = ?1 ORDER BY qi.sort_order",
            question_id,
        )
    }

    fn images_for_stimulus(&self, stimulus_id: i64) -> AppResult<Vec<ImageAsset>> {
        self.load_images(
            "SELECT i.id, i.sha256, i.rel_path, i.mime, i.width, i.height, i.alt_text
             FROM images i JOIN stimulus_images si ON si.image_id = i.id
             WHERE si.stimulus_group_id = ?1 ORDER BY si.sort_order",
            stimulus_id,
        )
    }

    fn load_images(&self, sql: &str, id: i64) -> AppResult<Vec<ImageAsset>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![id], |row| {
            let width: Option<i64> = row.get(4)?;
            let height: Option<i64> = row.get(5)?;
            let rel_path: String = row.get(2)?;
            let aspect = match (width, height) {
                (Some(w), Some(h)) if h != 0 => Some(w as f64 / h as f64),
                _ => None,
            };
            let missing = rel_path.starts_with("missing/") || !self.root.join(&rel_path).exists();
            let low_resolution = matches!((width, height), (Some(w), Some(h)) if w < 400 || h < 300);
            Ok(ImageAsset {
                id: row.get(0)?,
                sha256: row.get(1)?,
                rel_path,
                mime: row.get(3)?,
                width,
                height,
                aspect_ratio: aspect,
                alt_text: row.get(6)?,
                caption: row.get(6)?,
                missing,
                low_resolution,
                data_url: None,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    fn index_question(&self, id: i64) -> AppResult<()> {
        let q = self.conn.query_row(
            "SELECT stem_md, choices_json, explanation_md, unit, skill FROM questions WHERE id = ?1",
            params![id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )?;
        let tags = self.tags_for(id)?.join(" ");
        let choices_text = q
            .1
            .as_deref()
            .and_then(|s| serde_json::from_str::<Vec<Choice>>(s).ok())
            .map(|cs| {
                cs.into_iter()
                    .map(|c| c.text_md)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let _ = self
            .conn
            .execute("DELETE FROM questions_fts WHERE rowid = ?1", params![id]);
        self.conn.execute(
            "INSERT INTO questions_fts(rowid, stem_md, choices_text, explanation_md, tags, unit, skill)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                q.0,
                choices_text,
                q.2.unwrap_or_default(),
                tags,
                q.3.unwrap_or_default(),
                q.4.unwrap_or_default()
            ],
        )?;
        Ok(())
    }

    pub fn secrets_in_sqlite(&self) -> AppResult<Vec<String>> {
        let mut found = Vec::new();
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows.flatten() {
            let key = row.0.to_lowercase();
            if ["key", "token", "secret", "password", "credential", "authorization"]
                .iter()
                .any(|n| key.contains(n))
            {
                found.push(row.0);
            }
            let value = row.1.to_lowercase();
            if value.contains("sk-") || value.contains("bearer ") {
                found.push(row.1);
            }
        }
        Ok(found)
    }
}

pub struct NewQuestion<'a> {
    pub uuid: &'a str,
    pub subject_id: i64,
    pub stimulus_group_id: Option<i64>,
    pub kind: &'a str,
    pub stem_md: &'a str,
    pub choices: &'a [Choice],
    pub answer_key: Option<&'a str>,
    pub explanation_md: Option<&'a str>,
    pub scoring_notes_md: Option<&'a str>,
    pub unit: Option<&'a str>,
    pub skill: Option<&'a str>,
    pub difficulty: Option<i64>,
    pub calculator: Option<i64>,
    pub status: &'a str,
    pub import_id: i64,
}

pub fn reject_secret_key(key: &str) -> AppResult<()> {
    let lower = key.to_lowercase();
    for needle in ["key", "token", "secret", "password", "credential", "authorization"] {
        if lower.contains(needle) {
            return Err(AppError::msg(format!(
                "Settings cannot store secrets. '{key}' belongs in the Keychain."
            )));
        }
    }
    Ok(())
}

fn flags_for(q: &QuestionRecord) -> Vec<String> {
    let mut flags = Vec::new();
    if q.images.iter().any(|i| i.missing) {
        flags.push("Missing image".into());
    }
    if q.images.iter().any(|i| i.low_resolution) {
        flags.push("Low-resolution image".into());
    }
    flags
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn register_vec() -> AppResult<()> {
    unsafe {
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )));
    }
    Ok(())
}

fn ensure_vec_table(conn: &Connection) -> AppResult<()> {
    match conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS question_embeddings USING vec0(
            question_id INTEGER PRIMARY KEY,
            embedding FLOAT[384]
        );",
    ) {
        Ok(()) => Ok(()),
        Err(err) => {
            // Keep the rest of the M0 library usable if the vec extension failed to load.
            eprintln!("sqlite-vec unavailable: {err}");
            Ok(())
        }
    }
}

pub fn default_library_root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("APForge")
}
