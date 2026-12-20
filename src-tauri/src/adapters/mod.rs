pub mod composer;
pub mod embed;
pub mod llm;
pub mod mineru;
pub mod mock;

use crate::error::AppResult;
use crate::models::{ParsedDocument, SplitDocument};
use std::path::Path;

pub trait MinerUParser: Send + Sync {
    fn parse_file(&self, source: &Path, work_dir: &Path) -> AppResult<ParsedDocument>;
}

pub trait QuestionSplitter: Send + Sync {
    fn split(&self, document: &ParsedDocument) -> AppResult<SplitDocument>;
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
