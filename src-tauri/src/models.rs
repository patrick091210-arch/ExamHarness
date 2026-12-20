use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subject {
    pub id: i64,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportRecord {
    pub id: i64,
    pub source_name: String,
    pub source_kind: String,
    pub status: String,
    pub error_text: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Choice {
    pub key: String,
    pub text_md: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAsset {
    pub id: i64,
    pub sha256: String,
    pub rel_path: String,
    pub mime: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub aspect_ratio: Option<f64>,
    pub alt_text: Option<String>,
    pub caption: Option<String>,
    pub missing: bool,
    pub low_resolution: bool,
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StimulusGroup {
    pub id: i64,
    pub subject_id: i64,
    pub title: Option<String>,
    pub body_md: String,
    pub source_label: Option<String>,
    pub import_id: Option<i64>,
    pub images: Vec<ImageAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionRecord {
    pub id: i64,
    pub uuid: String,
    pub subject_id: i64,
    pub subject_code: String,
    pub stimulus_group_id: Option<i64>,
    pub kind: String,
    pub stem_md: String,
    pub choices: Vec<Choice>,
    pub answer_key: Option<String>,
    pub explanation_md: Option<String>,
    pub scoring_notes_md: Option<String>,
    pub unit: Option<String>,
    pub skill: Option<String>,
    pub difficulty: Option<i64>,
    pub calculator: Option<i64>,
    pub status: String,
    pub import_id: Option<i64>,
    pub tags: Vec<String>,
    pub source_year: Option<i64>,
    pub images: Vec<ImageAsset>,
    pub flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewItem {
    pub question: QuestionRecord,
    pub stimulus: Option<StimulusGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportQueue {
    pub import: ImportRecord,
    pub items: Vec<ReviewItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionEdit {
    pub id: i64,
    pub subject_id: i64,
    pub kind: String,
    pub stem_md: String,
    pub choices: Vec<Choice>,
    pub answer_key: Option<String>,
    pub scoring_notes_md: Option<String>,
    pub explanation_md: Option<String>,
    pub unit: Option<String>,
    pub skill: Option<String>,
    pub difficulty: Option<i64>,
    pub tags: Vec<String>,
    pub source_year: Option<i64>,
    pub alt_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub adapter_mode: String,
    pub mineru_mode: String,
    pub mineru_endpoint: String,
    pub llm_endpoint: String,
    pub llm_model: String,
    pub default_subject_id: Option<i64>,
    pub mineru_key_saved: bool,
    pub llm_key_saved: bool,
    pub search_mode: String,
    pub embedding_model: String,
    pub embedding_endpoint: String,
    pub embedding_key_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankSearchQuery {
    pub query: String,
    pub subject_id: Option<i64>,
    pub unit: Option<String>,
    pub kind: Option<String>,
    pub has_image: Option<bool>,
    pub difficulty: Option<i64>,
    pub mode: Option<String>,
    pub sort: Option<String>,
    pub sort_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub question: QuestionRecord,
    pub score: f32,
    pub keyword_score: Option<f32>,
    pub vector_score: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingModelInfo {
    pub id: i64,
    pub name: String,
    pub dimensions: i64,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportProgress {
    pub import_id: i64,
    pub stage: String,
    pub message: String,
    pub current: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedDocument {
    pub markdown: String,
    pub content_json: serde_json::Value,
    pub extract_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitChoice {
    pub key: String,
    pub text_md: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitStimulus {
    pub stimulus_id: String,
    pub title: Option<String>,
    pub body_md: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitQuestion {
    pub stimulus_id: Option<String>,
    pub subject: String,
    pub kind: String,
    pub unit: Option<String>,
    pub ced_tags: Vec<String>,
    pub stem: String,
    pub choices: Vec<SplitChoice>,
    pub answer: Option<String>,
    pub scoring_notes: Option<String>,
    pub difficulty: Option<i64>,
    pub source_year: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitDocument {
    pub stimuli: Vec<SplitStimulus>,
    pub questions: Vec<SplitQuestion>,
}
