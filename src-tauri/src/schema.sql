PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

CREATE TABLE IF NOT EXISTS schema_migrations (
  version     INTEGER PRIMARY KEY,
  applied_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS subjects (
  id    INTEGER PRIMARY KEY,
  code  TEXT NOT NULL UNIQUE,
  name  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS imports (
  id           INTEGER PRIMARY KEY,
  source_name  TEXT NOT NULL,
  source_kind  TEXT NOT NULL CHECK (source_kind IN ('pdf', 'latex', 'csv', 'image', 'folder')),
  status       TEXT NOT NULL CHECK (status IN ('queued', 'running', 'needs_review', 'done', 'failed')),
  error_text   TEXT,
  created_at   TEXT NOT NULL,
  finished_at  TEXT
);

CREATE TABLE IF NOT EXISTS stimulus_groups (
  id           INTEGER PRIMARY KEY,
  subject_id   INTEGER NOT NULL REFERENCES subjects(id),
  title        TEXT,
  body_md      TEXT NOT NULL,
  source_label TEXT,
  import_id    INTEGER REFERENCES imports(id),
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS images (
  id          INTEGER PRIMARY KEY,
  sha256      TEXT NOT NULL UNIQUE,
  rel_path    TEXT NOT NULL,
  mime        TEXT NOT NULL,
  width       INTEGER,
  height      INTEGER,
  alt_text    TEXT,
  created_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS questions (
  id                 INTEGER PRIMARY KEY,
  uuid               TEXT NOT NULL UNIQUE,
  subject_id         INTEGER NOT NULL REFERENCES subjects(id),
  stimulus_group_id  INTEGER REFERENCES stimulus_groups(id),
  kind               TEXT NOT NULL CHECK (kind IN ('mcq', 'frq')),
  stem_md            TEXT NOT NULL,
  choices_json       TEXT,
  answer_key         TEXT,
  explanation_md     TEXT,
  scoring_notes_md   TEXT,
  unit               TEXT,
  skill              TEXT,
  difficulty         INTEGER CHECK (difficulty BETWEEN 1 AND 5),
  calculator         INTEGER CHECK (calculator IN (0, 1)),
  status             TEXT NOT NULL CHECK (status IN ('draft', 'needs_review', 'approved', 'archived')),
  import_id          INTEGER REFERENCES imports(id),
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS question_images (
  question_id  INTEGER NOT NULL REFERENCES questions(id) ON DELETE CASCADE,
  image_id     INTEGER NOT NULL REFERENCES images(id),
  role         TEXT NOT NULL CHECK (role IN ('stem', 'choice', 'explanation')),
  sort_order   INTEGER NOT NULL,
  PRIMARY KEY (question_id, image_id, role)
);

CREATE TABLE IF NOT EXISTS stimulus_images (
  stimulus_group_id  INTEGER NOT NULL REFERENCES stimulus_groups(id) ON DELETE CASCADE,
  image_id           INTEGER NOT NULL REFERENCES images(id),
  sort_order         INTEGER NOT NULL,
  PRIMARY KEY (stimulus_group_id, image_id)
);

CREATE TABLE IF NOT EXISTS tags (
  id    INTEGER PRIMARY KEY,
  name  TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS question_tags (
  question_id  INTEGER NOT NULL REFERENCES questions(id) ON DELETE CASCADE,
  tag_id       INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (question_id, tag_id)
);

CREATE VIRTUAL TABLE IF NOT EXISTS questions_fts USING fts5(
  stem_md,
  choices_text,
  explanation_md,
  tags,
  unit,
  skill,
  content = '',
  contentless_delete = 1,
  tokenize = 'porter unicode61'
);

CREATE VIRTUAL TABLE IF NOT EXISTS stimulus_fts USING fts5(
  title,
  body_md,
  source_label,
  content = '',
  tokenize = 'porter unicode61'
);

CREATE TABLE IF NOT EXISTS embedding_models (
  id          INTEGER PRIMARY KEY,
  name        TEXT NOT NULL,
  dimensions  INTEGER NOT NULL,
  provider    TEXT NOT NULL CHECK (provider IN ('local', 'remote')),
  created_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS question_embedding_meta (
  question_id   INTEGER PRIMARY KEY REFERENCES questions(id) ON DELETE CASCADE,
  model_id      INTEGER NOT NULL REFERENCES embedding_models(id),
  content_hash  TEXT NOT NULL,
  embedded_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS exams (
  id                  INTEGER PRIMARY KEY,
  uuid                TEXT NOT NULL UNIQUE,
  title               TEXT NOT NULL,
  subject_id          INTEGER REFERENCES subjects(id),
  status              TEXT NOT NULL CHECK (status IN ('draft', 'compiled', 'exported')),
  template            TEXT NOT NULL CHECK (template IN ('ap_mcq', 'ap_frq', 'mixed')),
  time_limit_minutes  INTEGER,
  instructions_md     TEXT,
  request_text        TEXT,
  blueprint_json      TEXT,
  coverage_json       TEXT,
  failing_question_id INTEGER,
  created_at          TEXT NOT NULL,
  updated_at          TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS exam_sections (
  id          INTEGER PRIMARY KEY,
  exam_id     INTEGER NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
  title       TEXT NOT NULL,
  sort_order  INTEGER NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('mcq', 'frq'))
);

CREATE TABLE IF NOT EXISTS exam_items (
  id           INTEGER PRIMARY KEY,
  exam_id      INTEGER NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
  section_id   INTEGER REFERENCES exam_sections(id) ON DELETE SET NULL,
  question_id  INTEGER NOT NULL REFERENCES questions(id),
  sort_order   INTEGER NOT NULL,
  points       REAL,
  reason       TEXT,
  slot         TEXT,
  UNIQUE (exam_id, question_id)
);

CREATE TABLE IF NOT EXISTS exam_compiles (
  id                   INTEGER PRIMARY KEY,
  exam_id              INTEGER NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
  tectonic_status      TEXT NOT NULL CHECK (tectonic_status IN ('running', 'succeeded', 'failed')),
  pdf_rel_path         TEXT,
  log_text             TEXT,
  variant              TEXT,
  engine               TEXT,
  failing_question_id  INTEGER,
  compiled_at          TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS secret_refs (
  name              TEXT PRIMARY KEY,
  keychain_account  TEXT NOT NULL,
  updated_at        TEXT NOT NULL
);
