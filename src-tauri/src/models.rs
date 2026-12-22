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

fn default_true() -> bool {
    true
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
    pub compile_engine: String,
    pub tectonic_timeout_sec: i64,
    pub default_template: String,
    pub onboarding_complete: bool,
    #[serde(default = "default_true")]
    pub auto_compile_preview: bool,
    #[serde(default)]
    pub default_export_dir: Option<String>,
    #[serde(default)]
    pub embedding_dimensions: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingState {
    pub complete: bool,
    pub adapter_mode: String,
    pub mineru_key_saved: bool,
    pub llm_key_saved: bool,
    pub embedding_key_saved: bool,
    pub connectivity: String,
    pub connectivity_detail: String,
    pub default_template: String,
    pub tectonic_available: bool,
    pub xelatex_available: bool,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamBlueprint {
    pub title: String,
    pub subject_code: String,
    pub units: Vec<String>,
    pub mcq_count: i64,
    pub frq_count: i64,
    pub difficulty: Option<i64>,
    pub time_limit_minutes: Option<i64>,
    pub must_include_figures: bool,
    pub exclude_recent: bool,
    pub recent_year_cutoff: i64,
    pub request_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverageReport {
    pub units: Vec<String>,
    pub mcq_count: i64,
    pub frq_count: i64,
    pub figure_count: i64,
    pub difficulty_min: Option<i64>,
    pub difficulty_max: Option<i64>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamItemRecord {
    pub id: i64,
    pub question_id: i64,
    pub sort_order: i64,
    pub points: Option<f64>,
    pub reason: Option<String>,
    pub slot: Option<String>,
    pub question: QuestionRecord,
    pub stimulus: Option<StimulusGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamRecord {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub subject_id: Option<i64>,
    pub subject_code: Option<String>,
    pub status: String,
    pub template: String,
    pub time_limit_minutes: Option<i64>,
    pub instructions_md: Option<String>,
    pub request_text: Option<String>,
    pub blueprint: Option<ExamBlueprint>,
    pub coverage: Option<CoverageReport>,
    pub failing_question_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
    pub items: Vec<ExamItemRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaIssue {
    pub code: String,
    pub message: String,
    pub question_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaReport {
    pub ok: bool,
    pub issues: Vec<QaIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompileRecord {
    pub id: i64,
    pub exam_id: i64,
    pub tectonic_status: String,
    pub pdf_rel_path: Option<String>,
    pub log_text: Option<String>,
    pub variant: Option<String>,
    pub engine: Option<String>,
    pub failing_question_id: Option<i64>,
    pub compiled_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompileOutcome {
    pub exam: ExamRecord,
    pub qa: QaReport,
    pub student: CompileRecord,
    pub teacher: CompileRecord,
    pub engine: String,
    pub repair_attempts: i64,
    #[serde(default)]
    pub repaired_notes: Vec<RepairNote>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RepairNote {
    pub question_number: Option<usize>,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOutcome {
    pub exam: ExamRecord,
    pub student_pdf: String,
    pub teacher_pdf: String,
    pub latex_zip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryRow {
    pub exam_id: i64,
    pub title: String,
    pub status: String,
    pub compiled_at: Option<String>,
    pub compile_status: Option<String>,
    pub engine: Option<String>,
    pub student_pdf: Option<String>,
    pub teacher_pdf: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComposeRequest {
    pub request_text: Option<String>,
    pub blueprint: Option<ExamBlueprint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamItemEdit {
    pub exam_id: i64,
    pub question_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReorderRequest {
    pub exam_id: i64,
    pub question_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceRequest {
    pub exam_id: i64,
    pub question_id: i64,
    pub harder: bool,
}
