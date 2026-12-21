# APForge

APForge is a local macOS app for AP teachers. It imports source files, lets you review extracted items, stores approved questions in a local bank, composes a practice exam, and compiles student and teacher PDFs on the machine.

The desktop shell is Tauri 2. The UI is React, TypeScript, and Tailwind. Review math is rendered with KaTeX. Compiled pages are previewed with PDF.js. The Rust host owns SQLite, file I/O, Keychain, MinerU/LLM/embedding adapters, and the TeX compile.

The library is seeded with these subjects: AP Calculus AB, AP Calculus BC, AP Physics C: Mechanics, AP Physics C: Electricity and Magnetism, AP Physics 1, AP Chemistry, AP Biology, AP United States History, AP English Language, and AP Statistics.

## Workflow

The main window has four workspaces. Settings opens as a separate window.

1. **Import & Review** — pick a source, inspect the extracted items, edit LaTeX and metadata, then approve.
2. **Question Bank** — search and filter approved questions, inspect similar items, edit, or add an item to an exam.
3. **Exam Studio** — compose from a request, adjust the item list, run QA, compile a preview, and export.
4. **Exam History** — reopen a saved exam, preview its PDFs, export again, or open it in Exam Studio.

On first launch, a setup sheet checks connectivity, offers mock mode, and writes a default exam template (`mixed`, `ap_mcq`, or `ap_frq`). Mock mode is the default when no API keys are saved.

### Import & Review

**Import…** (⌘I) opens a file picker for PDF, TeX, PNG, JPEG, and CSV. The backend also treats `.latex`, GIF, WebP, TIFF, and folders as sources.

Each import:

1. Parses the source to Markdown and images.
2. Splits the extract into atomic MCQ and FRQ items, keeping shared stimuli together.
3. Copies figures into the library and rewrites image paths.
4. Leaves the items in **Needs Review**.

The review layout shows the import queue, a KaTeX preview, a LaTeX editor, and an inspector. You can edit the stem, choices, answer, scoring notes, subject, kind, unit, CED tags, difficulty, source year, and figure alt text. Figures smaller than 400×300 are flagged as low resolution. Missing figures are flagged, and an item with a missing image cannot be approved.

**Approve** files the item in the Question Bank and embeds it for search. When every item from an import is approved, that import is marked done.

In mock mode, the chosen file is only checked for existence. Parse and split always use the bundled Calculus BC fixture, including a shared velocity graph, a low-resolution sketch, and one missing image. The source files live in `src-tauri/fixtures/mock/` and ship inside the app resources so mock import works after install.

### Question Bank

The bank lists approved questions only. The toolbar search and inspector filters (subject, kind, unit, image, difficulty) run together. Columns sort by stem, kind, unit, difficulty, and status.

Search mode is set in Settings › Search:

- **Keyword** — SQLite FTS5
- **Semantic** — nearest-neighbor vectors in sqlite-vec
- **Hybrid** — reciprocal rank fusion of the two (the default)

The inspector shows the stem, choices, figures, answer, and explanation or scoring notes. **Similar items** ranks other approved questions by vector distance. You can edit an approved item or **Add to Exam**, which opens Exam Studio and appends the question. If no exam is open, APForge creates an untitled draft.

### Exam Studio

Compose from a natural-language request plus structured fields: subject, units, MCQ count, FRQ count, difficulty, time limit, “must include figures,” and “exclude recent items.” Recent means source year 2024 or later. The composer retrieves approved candidates with hybrid search, then selects and orders items. Stimulus groups stay together.

**Load Mock Bank** imports the Calculus BC fixture, approves every item that has no missing image, and switches adapter mode to mock.

After compose you can move items up or down, replace a selected item with a similar or harder one, remove an item, or add another approved question from the bank. The inspector shows coverage, QA, and compile status.

**Compile Preview** (⌘R) runs QA, then compiles a student PDF and a teacher PDF. QA checks LaTeX delimiters and braces, figure files, `keepaspectratio` and max width, MCQ choices A–E, numbering, and that every item has an answer. If compile fails, the engine may retry after a repair pass (up to three repairs). The failing item is marked in the list.

The preview toggles Student and Teacher. The student edition is the exam. The teacher edition adds keys on each item and an answer-key section with scoring notes.

**Export…** writes `student.pdf`, `teacher.pdf`, and `exam-latex.zip` (student TeX, teacher TeX, and figures). If the exam is not already compiled, export compiles first.

### Exam History

History lists every saved exam, newest update first, with compile time and status. Select a row to preview the student or teacher PDF. **Open in Studio** loads that exam into Exam Studio. **Export PDF…** writes the same student PDF, teacher PDF, and LaTeX zip as Exam Studio.

### Settings

Open Settings with ⌘, or **APForge › Settings…**. Panes:

| Pane | What it stores |
| --- | --- |
| General | Default subject; adapter mode Mock or Live |
| Library | The library folder path (read-only) |
| Compile | Engine (Automatic / Tectonic / system XeLaTeX / system pdflatex) and timeout, 5–600 seconds (default 120) |
| Search | Keyword, Semantic, or Hybrid; embedding model and endpoint |
| Accounts | MinerU endpoint and mode; LLM endpoint and model; MinerU, LLM, and embedding API keys |

API keys go to the OS credential store (macOS Keychain, service `app.apforge.desktop`). SQLite keeps only a reference that a key exists, never the secret.

## Mock mode and live keys

**Mock** is the default. Import, split, compose, compile repair, and embeddings use local fixtures and a deterministic mock embedder. No MinerU, LLM, or embedding key is required. The first-launch **Check Connection** step stays in mock mode when keys are absent.

**Live** uses the keys and endpoints in Settings › Accounts:

- **MinerU** parses the source. Cloud mode calls MinerU API v4 at the configured endpoint (default `https://mineru.net`) and needs a MinerU key. Custom mode posts the file to a local or custom endpoint; a key is optional.
- **LLM** splits the extract into questions and, in Exam Studio, selects items and repairs failed LaTeX. It calls an OpenAI-compatible `/v1/chat/completions` endpoint (defaults: `https://api.openai.com`, model `gpt-4o-mini`) and needs an LLM key.
- **Embeddings** power semantic and hybrid search. Defaults are model `mock-embed` and hybrid search. Live models are `text-embedding-3-small` (OpenAI-compatible, key required unless the endpoint is local), and `bge-m3` or `nomic-embed-text` (default endpoint `http://127.0.0.1:11434`). Settings also lists **MiniLM local**; that option still calls the configured `/v1/embeddings` endpoint and does not ship a MiniLM runtime.

While adapter mode is Mock, embeddings stay on the mock embedder even if another model is selected in Settings.

## Local library

The library lives in the OS data directory under `APForge`:

- macOS: `~/Library/Application Support/APForge`
- Override with the `APFORGE_LIBRARY` environment variable

Settings › Library shows the resolved path. The folder holds `library.sqlite` (WAL), copied figures under `assets/questions/`, per-import extracts under `imports/`, compile work under `compiles/`, preview PDFs under `previews/`, export files under `exports/`, and a default template marker under `templates/`.

## Compile and export

Compile prefers the bundled Tectonic 0.15.0 sidecar. Automatic mode uses Tectonic when it is present, then system `pdflatex`, then system `xelatex`. Settings › Compile can force Tectonic, XeLaTeX, or pdflatex. XeLaTeX and pdflatex stay disabled when those binaries are not on `PATH`.

Each successful compile writes student and teacher PDFs into the library. Export copies those PDFs and builds the LaTeX zip under `exports/<exam-uuid>/`.

## Develop

Needs Node.js, npm, and a Rust toolchain. On Apple Silicon:

```bash
npm install
bash scripts/fetch-tectonic.sh
npm run tauri dev
```

`scripts/fetch-tectonic.sh` downloads Tectonic 0.15.0 for `aarch64-apple-darwin` into `src-tauri/binaries/`. The desktop app is required for import, save, compile, and export. A browser-only Vite session cannot talk to the Rust host.

## Test

```bash
bash scripts/fetch-tectonic.sh
npm test
```

Frontend tests are `tsc --noEmit`. Rust tests cover mock ingest, bank search, compose/QA/compile/export, first-launch defaults, Tectonic detection, and a mock smoke path from import through export. The macOS Keychain round-trip test runs only on macOS.

## Build the Apple Silicon app and dmg

On an Apple Silicon Mac:

```bash
bash scripts/package-macos.sh
```

The script exits on any other OS or CPU. It fetches Tectonic, runs `npm install`, then:

```bash
npm run tauri build -- --target aarch64-apple-darwin --bundles app,dmg
```

It checks that `APForge.app`, a `.dmg`, and the Tectonic sidecar exist, then prints each artifact path and size. Bundle targets and a macOS 12.0 minimum are set in `src-tauri/tauri.conf.json`. A `.dmg` exists only after this script (or an equivalent `tauri build`) finishes and the file is present on disk.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| ⌘I | Import… |
| ⌘K | Focus search |
| ⌘F | Find in this view |
| ⌘N | New exam |
| ⌘R | Compile preview |
| ⌘, | Settings |
| ⌘⌥I | Show or hide the inspector |
| ⌘⇧/ | APForge Help |

The menu bar also switches workspaces, toggles the sidebar, approves the selected review item, and exports the current exam.

## Current limits

- The packaged `.app` is ad-hoc signed. The build does not use a Developer ID certificate and is not notarized. Gatekeeper may block a downloaded copy until you open it explicitly.
- After relaunch, Exam Studio does not restore the last exam. Open it from Exam History with **Open in Studio**.
- Mock import does not parse the file you picked; it always loads the Calculus BC fixture.
- **Load Mock Bank** sets adapter mode to mock.
- Settings › Library shows the path and does not move the library.
- Export writes into the library `exports/` folder. It does not open a save dialog.
- **MiniLM local** is a settings label only. There is no bundled MiniLM model.
- System XeLaTeX and pdflatex are optional. Compile uses them only when they are installed and selected or when Tectonic is missing.
