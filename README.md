# APForge

Local AP question bank and exam composer. Milestone 3 adds Exam Studio: blueprint composition, QA, Tectonic compile, and student/teacher export.

## Run

```bash
npm install
npm run tauri dev
```

Mock mode is the default, so Import & Review, Question Bank search, and Exam Studio compose and export work without API keys. Live MinerU, LLM, and embedding keys go in Settings › Accounts and stay in the OS credential store, never in SQLite. Search settings choose hybrid, keyword, or semantic mode and an embedding model such as `text-embedding-3-small`, `bge-m3`, or `nomic-embed-text`. Compile Preview uses Tectonic when it is installed, otherwise pdflatex.

## Test

```bash
npm test
```

The Rust end-to-end tests run the mock ingest path, the mock bank path, and the mock compose path: QA, compile a math exam with a figure, and export student PDF, teacher PDF, and a LaTeX zip.

## macOS delivery

The product target is a drag-install `.app` / `.dmg`. This repository currently builds on Linux for development. Packaging is a later milestone.
