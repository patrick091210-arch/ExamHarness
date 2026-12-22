# APForge

APForge is a local macOS (Apple Silicon) desktop application for AP teachers. It imports exam PDFs, scans, and LaTeX files, lets you review and edit extracted items side-by-side with the original page, stores approved questions in a local searchable bank, composes practice exams from natural-language requests, and compiles print-ready Student and Teacher PDFs on-device.

The desktop shell is **Tauri 2**. The UI is **React 19 + TypeScript + Tailwind CSS** in Simplified Chinese (while keeping AP question stems, choices, and answers in their original English). Review math renders with **KaTeX**, compiled PDFs render with **PDF.js**, and the **Rust** host owns SQLite (WAL + FTS5 + `sqlite-vec`), file I/O, macOS Keychain storage, MinerU/LLM/embedding adapters, background cancellable task execution, and LaTeX compilation via bundled **Tectonic 0.15.0**.

Seeded subjects (all 10 localized in Chinese): AP Calculus AB, AP Calculus BC, AP Physics C: Mechanics, AP Physics C: Electricity and Magnetism, AP Physics 1, AP Chemistry, AP Biology, AP United States History, AP English Language, and AP Statistics.

## Workflow

The main window has four workspaces plus a dedicated **Settings & Setup Wizard** window (`⌘,` or via the sidebar footer button):

1. **导入与核对 (Import & Review)** — drag-and-drop or pick a file, monitor the 6-stage background import progress, inspect items side-by-side against the original PDF page, batch-approve clean items or edit LaTeX/metadata, and delete with `⌘Z` undo.
2. **题库 (Question Bank)** — search approved questions with FTS5 keyword, semantic vector, or hybrid RRF search, filter by subject/type/unit/figures, inspect similar items, rebuild vector embeddings in the background, edit, or add directly to an exam.
3. **组卷 (Exam Studio)** — describe an exam in Chinese or English (or choose a quick preset), compose via a cancellable 6-stage background task with live progress, reorder/replace/add/remove items, run QA & preview Student/Teacher PDFs, and export to a remembered folder.
4. **历史试卷 (Exam History)** — browse all generated exams, preview Student/Teacher PDFs, export again, or reopen in Exam Studio.

### 5-Step Guided Setup Wizard

On first launch — and anytime later via **设置 → 启动配置向导** — a 5-step guided setup wizard walks through configuration with live connection testing at every step:

1. **选择方式** — choose between zero-config offline demo mode (`先用示例题体验`), local free models (`LM Studio / Ollama`), or cloud/custom APIs.
2. **文档识别 (MinerU)** — choose MinerU Cloud API v4 or a self-hosted/local MinerU endpoint, with live probe testing.
3. **AI 模型 (LLM)** — pick from 10 presets (**LM Studio, Ollama, DeepSeek, SiliconFlow, DashScope/百炼, Zhipu/智谱, OpenAI, OpenRouter, Google Gemini, or Custom OpenAI-compatible**) or type any Base URL and model name, plus one-click **拉取可用模型** (`/v1/models` with Ollama `/api/tags` fallback).
4. **智能搜题 (Embeddings)** — choose built-in offline index (`mock-embed`, 384 dims), share the LLM provider & key, or configure an independent embedding endpoint/model. Arbitrary vector dimensions (e.g., LM Studio `Qwen3-Embedding-4B-GGUF` 2560 dims, `bge-m3` 1024 dims, `text-embedding-3-large` 3072 dims) are auto-detected and synced to `sqlite-vec`.
5. **检查并开始** — concurrently checks all four services (MinerU, LLM, Embedding, Typeset) with latency reporting before saving.

### Settings (`⌘,`)

Settings opens in a resizable `780×680` window with four tabs and a top **启动配置向导** CTA:

| Pane | What it manages |
| --- | --- |
| 连接状态 | Live concurrent health check of MinerU, AI Model, Embeddings, and Typeset engine |
| 模型与接口 | Adapter mode (Live / Mock), MinerU mode/endpoint/key, LLM presets/Base URL/model discovery/key, Embedding presets/Base URL/arbitrary model/auto-detected dimensions/key, per-service live test buttons |
| 排版与存储 | Default subject, remembered default export folder picker, library folder path (Reveal in Finder), background one-click vector reindexing |
| 高级选项 | Search mode (Hybrid / Keyword / Semantic), 1.5s auto-compile preview toggle, compile engine (`auto` / `tectonic` / `xelatex` / `pdflatex`), compile timeout (5–600s) |

API keys are stored exclusively in the OS credential store (**macOS Keychain**, service `app.apforge.desktop`, with in-process caching to avoid repeated IPC prompts). SQLite stores only a boolean reference, never raw secrets.

## Concurrency & Progress UX

- All database, Keychain, filesystem, network, and compilation commands execute off the main thread (`spawn_blocking` + SQLite WAL + 10s `busy_timeout`), using short-lived connections for long I/O so tab switches, searches, and previews never freeze.
- Long-running workflows (Import & Parse, Exam Compose & Compile, PDF Export, Vector Reindex) run as cancellable background tasks with unified multi-stage progress panels, a top-bar progress capsule, macOS Dock progress indicator, and actionable recovery prompts.
- All interactive operations (PDF decoding/rendering, batch approval, search, similar-item lookup, connection testing, model discovery) show inline progress indicators, and destructive actions use non-blocking confirmation dialogs with `⌘Z` undo.

## Local Library

Stored in the OS application data directory (override with `APFORGE_LIBRARY`):

- macOS: `~/Library/Application Support/APForge`
- Contains `library.sqlite` (WAL), `assets/questions/`, `imports/`, `compiles/`, `previews/`, `exports/`, and `templates/`.
- Workspace tab and last opened exam ID are automatically persisted and restored on relaunch.

## Compile & Export

- Prefers the bundled **Tectonic 0.15.0** sidecar (`src-tauri/binaries/tectonic-aarch64-apple-darwin`), with optional fallback to system `pdflatex` or `xelatex`.
- Automatic LaTeX repair retries up to 3 times on compile errors and shows a before/after diff sheet.
- Export writes `学生卷.pdf`, `解析卷.pdf`, and `试卷源码.zip` (preserving repaired `.tex` sources and figures) to the chosen or remembered export directory.

## Develop

Requires Node.js (v20+), npm, and a Rust toolchain on Apple Silicon macOS:

```bash
npm install
bash scripts/fetch-tectonic.sh
npm run tauri dev
```

## Test

```bash
bash scripts/fetch-tectonic.sh
npm test
```

- **Frontend (`npm run test:frontend`)**: `tsc --noEmit` + Node unit tests (`src/providers.test.ts`).
- **Rust (`npm run test:rust`)**: 73+ unit & regression tests covering SQLite WAL concurrency, migrations, MinerU/LLM/embedding adapters, dynamic embedding dimensions, model discovery, QA & LaTeX escaping, compose/compile/export, soft-delete undo, and task progress invariants.

## Build Apple Silicon `.app` and `.dmg`

```bash
bash scripts/package-macos.sh
```

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `⌘I` | 导入试卷… (Import) |
| `⌘K` | 聚焦搜索 (Focus search) |
| `⌘F` | 在当前页查找 (Find in view) |
| `⌘N` | 新建试卷 (New exam) |
| `⌘R` | 生成预览 (Compile preview) |
| `⌘Z` | 撤销删除 (Undo delete) |
| `⌘,` | 设置与配置向导 (Settings) |
| `⌘⌥I` | 显示/隐藏详情栏 (Toggle inspector) |
| `⌘.` | 取消当前后台任务 (Cancel active task) |
| `⌘⇧/` | APForge 帮助 (Help) |
