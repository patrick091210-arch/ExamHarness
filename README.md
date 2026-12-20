# APForge

Local AP question bank and exam composer. Milestone 2 adds configurable embeddings, sqlite-vec plus FTS5 hybrid search, and the Question Bank.

## Run

```bash
npm install
npm run tauri dev
```

Mock mode is the default, so Import & Review and Question Bank search work without API keys. Live MinerU, LLM, and embedding keys go in Settings › Accounts and stay in the OS credential store, never in SQLite. Search settings choose hybrid, keyword, or semantic mode and an embedding model such as `text-embedding-3-small`, `bge-m3`, or `nomic-embed-text`.

## Test

```bash
npm test
```

The Rust end-to-end tests run the mock ingest path and the mock bank path: embed, filter, hybrid search, edit.

## macOS delivery

The product target is a drag-install `.app` / `.dmg`. This repository currently builds on Linux for development. Packaging is a later milestone.
