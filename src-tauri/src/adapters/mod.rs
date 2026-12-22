pub mod chunk;
pub mod composer;
pub mod embed;
pub mod llm;
pub mod mineru;
pub mod mock;

use crate::error::AppResult;
use crate::models::{ParsedDocument, SplitDocument};
use std::path::Path;

/// Live status from a document-recognition poll. Page counts come from the
/// service (`extract_progress`); they are never estimated.
#[derive(Debug, Clone, Default)]
pub struct ParseTick {
    pub state: String,
    pub extracted_pages: Option<u32>,
    pub total_pages: Option<u32>,
    pub uploaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

pub trait MinerUParser: Send + Sync {
    fn parse_file(&self, source: &Path, work_dir: &Path) -> AppResult<ParsedDocument>;

    /// Same as `parse_file`, reporting each poll. `cancel` is checked between polls.
    fn parse_file_with(
        &self,
        source: &Path,
        work_dir: &Path,
        on_tick: &mut dyn FnMut(ParseTick),
        cancel: &dyn Fn() -> bool,
    ) -> AppResult<ParsedDocument> {
        self.parse_file_with_wait(source, work_dir, on_tick, cancel, &|| false)
    }

    fn parse_file_with_wait(
        &self,
        source: &Path,
        work_dir: &Path,
        _on_tick: &mut dyn FnMut(ParseTick),
        cancel: &dyn Fn() -> bool,
        _wait_more: &dyn Fn() -> bool,
    ) -> AppResult<ParsedDocument> {
        if cancel() {
            return Err(crate::error::AppError::Cancelled);
        }
        self.parse_file(source, work_dir)
    }
}

pub trait QuestionSplitter: Send + Sync {
    fn split(&self, document: &ParsedDocument) -> AppResult<SplitDocument>;

    /// `on_chunk(done, total, questions_so_far)` after each chunk.
    fn split_with(
        &self,
        document: &ParsedDocument,
        _on_chunk: &mut dyn FnMut(u32, u32, u32),
        cancel: &dyn Fn() -> bool,
    ) -> AppResult<SplitDocument> {
        if cancel() {
            return Err(crate::error::AppError::Cancelled);
        }
        self.split(document)
    }
}

pub trait EmbeddingProvider: Send + Sync {
    fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>>;
    fn dimensions(&self) -> usize;
    fn model_name(&self) -> &str;
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CandidateCard {
    pub question_id: i64,
    pub kind: String,
    pub unit: Option<String>,
    pub difficulty: Option<i64>,
    pub source_year: Option<i64>,
    pub has_figure: bool,
    pub stimulus_group_id: Option<i64>,
    pub stem: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SelectionItem {
    pub question_id: i64,
    pub reason: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SelectionResult {
    pub items: Vec<SelectionItem>,
    pub coverage_notes: Vec<String>,
}

pub trait ExamComposer: Send + Sync {
    fn select(
        &self,
        blueprint: &crate::models::ExamBlueprint,
        candidates: &[CandidateCard],
    ) -> AppResult<SelectionResult>;
    fn repair(&self, source: &str, log: &str) -> AppResult<String>;
}
