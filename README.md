# APForge

Local AP question bank and exam composer. Milestone 4 is the HIG pass and macOS packaging: dark mode, native menus and shortcuts, a first-launch wizard, bundled Tectonic, and an Apple Silicon `.app` / `.dmg` build.

## Run

```bash
npm install
bash scripts/fetch-tectonic.sh
npm run tauri dev
```

Mock mode is the default, so Import & Review, Question Bank search, and Exam Studio compose and export work without API keys. The first-launch wizard checks connectivity and writes the default exam template. Live MinerU, LLM, and embedding keys go in Settings › Accounts and stay in the macOS Keychain, never in SQLite.

Compile uses the bundled Tectonic sidecar. Settings › Compile can switch to system XeLaTeX when it is installed.

## Test

```bash
bash scripts/fetch-tectonic.sh
npm test
```

The Rust tests cover mock ingest, bank search, compose/compile/export, first-launch defaults, and the full mock smoke path.

## macOS delivery

```bash
bash scripts/package-macos.sh
```

The script downloads Tectonic for Apple Silicon, then builds `APForge.app` and a `.dmg`. It prints each artifact path and size. A `.dmg` exists only after that script (or an equivalent `tauri build`) finishes and the file is checked on disk.
