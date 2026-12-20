# APForge

Local AP question bank and exam composer. Milestone 1 covers MinerU ingest, structured question split, image management, human review, and the SQLite library.

## Run

```bash
npm install
npm run tauri dev
```

Mock mode is the default, so Import & Review works without API keys. Live MinerU and LLM keys go in Settings › Accounts and stay in the OS credential store, never in SQLite.

## Test

```bash
npm test
```

The Rust end-to-end test runs the mock path: import, review, save.

## macOS delivery

The product target is a drag-install `.app` / `.dmg`. This repository currently builds on Linux for development. Packaging is a later milestone.
