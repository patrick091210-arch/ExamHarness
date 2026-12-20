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
