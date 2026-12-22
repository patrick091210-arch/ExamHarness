export type Subject = { id: number; code: string; name: string };

export type Choice = { key: string; text_md: string };

export type ImageAsset = {
  id: number;
  sha256: string;
  rel_path: string;
  mime: string;
  width: number | null;
  height: number | null;
  aspect_ratio: number | null;
  alt_text: string | null;
  caption: string | null;
  missing: boolean;
  low_resolution: boolean;
  data_url: string | null;
};

export type StimulusGroup = {
  id: number;
  subject_id: number;
  title: string | null;
  body_md: string;
  source_label: string | null;
  import_id: number | null;
  images: ImageAsset[];
};

export type QuestionRecord = {
  id: number;
  uuid: string;
  subject_id: number;
  subject_code: string;
  stimulus_group_id: number | null;
  kind: string;
  stem_md: string;
  choices: Choice[];
  answer_key: string | null;
  explanation_md: string | null;
  scoring_notes_md: string | null;
  unit: string | null;
  skill: string | null;
  difficulty: number | null;
  calculator: number | null;
  status: string;
  import_id: number | null;
  tags: string[];
  source_year: number | null;
  images: ImageAsset[];
  flags: string[];
};

export type ReviewItem = {
  question: QuestionRecord;
  stimulus: StimulusGroup | null;
};

export type ImportRecord = {
  id: number;
  source_name: string;
  source_kind: string;
  status: string;
  error_text: string | null;
  created_at: string;
  finished_at: string | null;
};

export type ImportQueue = {
  import: ImportRecord;
  items: ReviewItem[];
};

export type QuestionEdit = {
  id: number;
  subject_id: number;
  kind: string;
  stem_md: string;
  choices: Choice[];
  answer_key: string | null;
  scoring_notes_md: string | null;
  explanation_md: string | null;
  unit: string | null;
  skill: string | null;
  difficulty: number | null;
  tags: string[];
  source_year: number | null;
  alt_text: string | null;
};

export type AppSettings = {
  adapter_mode: string;
  mineru_mode: string;
  mineru_endpoint: string;
  llm_endpoint: string;
  llm_model: string;
  default_subject_id: number | null;
  mineru_key_saved: boolean;
  llm_key_saved: boolean;
  search_mode: string;
  embedding_model: string;
  embedding_endpoint: string;
  embedding_key_saved: boolean;
  compile_engine: string;
  tectonic_timeout_sec: number;
  default_template: string;
  onboarding_complete: boolean;
  auto_compile_preview?: boolean;
  default_export_dir?: string | null;
  embedding_dimensions?: number | null;
};

export type RemoteModelInfo = {
  id: string;
  isEmbedding: boolean;
};

export type ServiceTestRequest = {
  service: "mineru" | "llm" | "embedding" | "typeset";
  endpoint: string;
  model?: string | null;
  mineruMode?: string | null;
  apiKey?: string | null;
};

export type ServiceTestResult = {
  service: string;
  light: "green" | "yellow" | "red";
  friendlyMessage: string;
  detail: string | null;
  latencyMs: number;
  detectedModels: RemoteModelInfo[];
  detectedDimensions: number | null;
  suggestedAction: string;
};

export type OnboardingState = {
  complete: boolean;
  adapter_mode: string;
  mineru_key_saved: boolean;
  llm_key_saved: boolean;
  embedding_key_saved: boolean;
  connectivity: string;
  connectivity_detail: string;
  default_template: string;
  tectonic_available: boolean;
  xelatex_available: boolean;
};

export type EngineAvailability = {
  tectonic: boolean;
  xelatex: boolean;
  pdflatex: boolean;
  tectonic_path: string | null;
};

export type BankSearchQuery = {
  query: string;
  subject_id: number | null;
  unit: string | null;
  kind: string | null;
  has_image: boolean | null;
  difficulty: number | null;
  mode: string | null;
  sort: string | null;
  sort_dir: string | null;
};

export type SearchHit = {
  question: QuestionRecord;
  score: number;
  keyword_score: number | null;
  vector_score: number | null;
};

export type EmbeddingModelInfo = {
  id: number;
  name: string;
  dimensions: number;
  provider: string;
};

export type ImportProgress = {
  import_id: number;
  stage: string;
  message: string;
  current: number;
  total: number;
};

export type Workspace = "import" | "bank" | "studio" | "history";

export type ExamBlueprint = {
  title: string;
  subject_code: string;
  units: string[];
  mcq_count: number;
  frq_count: number;
  difficulty: number | null;
  time_limit_minutes: number | null;
  must_include_figures: boolean;
  exclude_recent: boolean;
  recent_year_cutoff: number;
  request_text: string | null;
};

export type CoverageReport = {
  units: string[];
  mcq_count: number;
  frq_count: number;
  figure_count: number;
  difficulty_min: number | null;
  difficulty_max: number | null;
  notes: string[];
};

export type ExamItemRecord = {
  id: number;
  question_id: number;
  sort_order: number;
  points: number | null;
  reason: string | null;
  slot: string | null;
  question: QuestionRecord;
  stimulus: StimulusGroup | null;
};

export type ExamRecord = {
  id: number;
  uuid: string;
  title: string;
  subject_id: number | null;
  subject_code: string | null;
  status: string;
  template: string;
  time_limit_minutes: number | null;
  instructions_md: string | null;
  request_text: string | null;
  blueprint: ExamBlueprint | null;
  coverage: CoverageReport | null;
  failing_question_id: number | null;
  created_at: string;
  updated_at: string;
  items: ExamItemRecord[];
};

export type QaIssue = {
  code: string;
  message: string;
  question_id: number | null;
};

export type QaReport = {
  ok: boolean;
  issues: QaIssue[];
};

export type CompileRecord = {
  id: number;
  exam_id: number;
  tectonic_status: string;
  pdf_rel_path: string | null;
  log_text: string | null;
  variant: string | null;
  engine: string | null;
  failing_question_id: number | null;
  compiled_at: string;
};

export type CompileOutcome = {
  exam: ExamRecord;
  qa: QaReport;
  student: CompileRecord;
  teacher: CompileRecord;
  engine: string;
  repair_attempts: number;
  repaired_notes?: { question_number: number | null; before: string; after: string }[];
};

export type ExportOutcome = {
  exam: ExamRecord;
  student_pdf: string;
  teacher_pdf: string;
  latex_zip: string;
};

export type HistoryRow = {
  exam_id: number;
  title: string;
  status: string;
  compiled_at: string | null;
  compile_status: string | null;
  engine: string | null;
  student_pdf: string | null;
  teacher_pdf: string | null;
};

export type ComposeRequest = {
  request_text: string | null;
  blueprint: ExamBlueprint | null;
};
