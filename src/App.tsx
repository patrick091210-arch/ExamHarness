import { useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  approveQuestion,
  bankUnits,
  engineAvailability,
  getOnboarding,
  getReviewQueue,
  getSettings,
  getSubjects,
  startImport,
  waitForTask,
  previewDeleteImport,
  deleteImport,
  restoreDeleted,
  previewDeleteQuestion,
  deleteQuestion,
  inTauri,
  libraryPath,
  onImportProgress,
  onMenu,
  pickImportFile,
  removeSecret,
  saveQuestion,
  saveSettings,
  setSecret,
} from "./api";
import { TaskCapsule } from "./tasks/TaskCapsule";
import { TaskGallery } from "./tasks/TaskGallery";
import { TaskProgressPanel } from "./tasks/TaskProgressPanel";
import { useTasks } from "./tasks/useTasks";
import { ExamHistory } from "./ExamHistory";
import { ExamStudio } from "./ExamStudio";
import { FirstLaunch } from "./FirstLaunch";
import { KatexPreview } from "./KatexPreview";
import { QuestionBank } from "./QuestionBank";
import type {
  AppSettings,
  EngineAvailability,
  ExamRecord,
  ImportProgress,
  ImportQueue,
  OnboardingState,
  QuestionEdit,
  ReviewItem,
  Subject,
  Workspace,
} from "./types";

const WORKSPACES: { id: Workspace; label: string }[] = [
  { id: "import", label: "Import & Review" },
  { id: "bank", label: "Question Bank" },
  { id: "studio", label: "Exam Studio" },
  { id: "history", label: "Exam History" },
];

export default function App() {
  const params = new URLSearchParams(window.location.search);
  if (params.get("window") === "settings") {
    return <SettingsWindow />;
  }
  if (params.get("window") === "task-gallery" && import.meta.env.DEV) {
    return <TaskGallery />;
  }
  return <PrimaryWindow />;
}

function PrimaryWindow() {
  const [workspace, setWorkspace] = useState<Workspace>("import");
  const [sidebar, setSidebar] = useState(true);
  const [inspector, setInspector] = useState(true);
  const [search, setSearch] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [queue, setQueue] = useState<ImportQueue[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [units, setUnits] = useState<string[]>([]);
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [exam, setExam] = useState<ExamRecord | null>(null);
  const [pendingQuestionId, setPendingQuestionId] = useState<number | null>(null);
  const [onboarding, setOnboarding] = useState<OnboardingState | null>(null);
  const [helpOpen, setHelpOpen] = useState(false);
  const [compileNonce, setCompileNonce] = useState(0);
  const [exportNonce, setExportNonce] = useState(0);
  const { tasks, cancel } = useTasks();
  const [panelOpen, setPanelOpen] = useState(false);
  const undoRef = useRef<import("./api").DeleteUndo | null>(null);
  useEffect(() => {
    const onUndo = (event: Event) => {
      undoRef.current = (event as CustomEvent).detail;
    };
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key === "z" && undoRef.current) {
        event.preventDefault();
        const undo = undoRef.current;
        undoRef.current = null;
        void restoreDeleted(undo).then(() => refresh());
      }
    };
    window.addEventListener("apforge-undo", onUndo);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("apforge-undo", onUndo);
      window.removeEventListener("keydown", onKey);
    };
  }, []);
  const taskViews = Object.values(tasks);
  const focusTask =
    taskViews.find((view) => !["completed", "failed", "cancelled"].includes(view.latest.status)) ??
    taskViews.find((view) => view.latest.status === "failed" || view.latest.status === "completed");

  const selected = useMemo(() => {
    for (const group of queue) {
      const item = group.items.find((i) => i.question.id === selectedId);
      if (item) return item;
    }
    return null;
  }, [queue, selectedId]);

  async function refresh() {
    const [nextQueue, nextSubjects, nextUnits] = await Promise.all([
      getReviewQueue(),
      getSubjects(),
      bankUnits(),
    ]);
    setQueue(nextQueue);
    setSubjects(nextSubjects);
    setUnits(nextUnits);
    if (!selectedId) {
      const first = nextQueue.flatMap((g) => g.items)[0];
      if (first) setSelectedId(first.question.id);
    }
  }

  // The menu listener is registered once, so it calls through a ref that is
  // reassigned every render; a direct closure would keep the first render's state.
  const menuHandler = useRef<(id: string) => void>(() => {});
  menuHandler.current = (id: string) => {
    if (id === "import") void beginImport();
    if (id === "toggle_sidebar") setSidebar((v) => !v);
    if (id === "toggle_inspector") setInspector((v) => !v);
    if (id === "search" || id === "find") searchRef.current?.focus();
    if (id === "view_import") setWorkspace("import");
    if (id === "view_bank") setWorkspace("bank");
    if (id === "view_studio") setWorkspace("studio");
    if (id === "view_history") setWorkspace("history");
    if (id === "approve" && selectedId) void approveSelected();
    if (id === "reveal_bank") setWorkspace("bank");
    if (id === "help") setHelpOpen(true);
    if (id === "new_exam") {
      setWorkspace("studio");
      setExam(null);
    }
    if (id === "compile") {
      setWorkspace("studio");
      setCompileNonce((n) => n + 1);
    }
    if (id === "export_pdf") {
      setWorkspace("studio");
      setExportNonce((n) => n + 1);
    }
    if (id === "add_to_exam") setWorkspace("studio");
  };

  useEffect(() => {
    if (!inTauri()) {
      setError("Open APForge as the desktop app to import and save. Mock ingest is covered by the Rust end-to-end test.");
      return;
    }
    refresh().catch((err) => setError(String(err)));
    getOnboarding()
      .then(setOnboarding)
      .catch((err) => setError(String(err)));
    let stopProgress: (() => void) | undefined;
    let stopMenu: (() => void) | undefined;
    onImportProgress(setProgress).then((fn) => {
      stopProgress = fn;
    });
    onMenu((id) => menuHandler.current(id)).then((fn) => {
      stopMenu = fn;
    });
    return () => {
      stopProgress?.();
      stopMenu?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function beginImport() {
    setError(null);
    const path = await pickImportFile();
    if (!path) return;
    setBusy(true);
    try {
      const handle = await startImport(path);
      setPanelOpen(true);
      await waitForTask(handle.taskId);
      await refresh();
      setWorkspace("import");
    } catch (err) {
      setError(String(err));
      // The failed import row is written before the error returns; show it.
      await refresh().catch(() => undefined);
    } finally {
      setBusy(false);
      setProgress(null);
    }
  }

  async function approveSelected() {
    if (!selected) return;
    setError(null);
    try {
      await approveQuestion(selected.question.id);
      await refresh();
    } catch (err) {
      setError(String(err));
    }
  }

  // An error belongs to the page where it happened; leaving that page clears it.
  useEffect(() => {
    setError(null);
  }, [workspace]);

  const title =
    workspace === "import"
      ? "Import & Review"
      : workspace === "bank"
        ? "Question Bank"
        : workspace === "studio"
          ? exam?.title || "Exam Studio"
          : "Exam History";

  useEffect(() => {
    document.title = title;
    if (inTauri()) {
      void getCurrentWindow().setTitle(title);
    }
  }, [title]);

  return (
    <div className={`app-shell ${sidebar ? "" : "sidebar-hidden"}`}>
      {sidebar && (
        <nav className="sidebar" aria-label="Workspaces">
          {WORKSPACES.map((item) => (
            <button
              key={item.id}
              aria-current={workspace === item.id ? "page" : undefined}
              onClick={() => setWorkspace(item.id)}
            >
              {item.label}
            </button>
          ))}
        </nav>
      )}
      <div className="main-col">
        <header className="toolbar">
          <button
            className="btn"
            aria-label={sidebar ? "Hide Sidebar" : "Show Sidebar"}
            onClick={() => setSidebar((v) => !v)}
          >
            Sidebar
          </button>
          <h1>{title}</h1>
          {workspace === "import" && (
            <button className="btn" onClick={() => void beginImport()} disabled={busy}>
              Import…
            </button>
          )}
          {progress && (
            <div className="progress" aria-label={progress.message} title={progress.message}>
              <span style={{ width: `${(progress.current / progress.total) * 100}%` }} />
            </div>
          )}
          <TaskCapsule views={taskViews} onOpen={() => setPanelOpen(true)} />
          <input
            ref={searchRef}
            type="search"
            placeholder={
              workspace === "import"
                ? "Search imports"
                : workspace === "bank"
                  ? "Search questions"
                  : "Search"
            }
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            aria-label="Search"
          />
          <button
            className="btn"
            aria-label={inspector ? "Hide Inspector" : "Show Inspector"}
            onClick={() => setInspector((v) => !v)}
          >
            Inspector
          </button>
          {workspace === "import" && (
            <button
              className="btn-prominent"
              onClick={() => void approveSelected()}
              disabled={!selected || selected.question.status === "approved"}
            >
              {selected?.question.status === "approved" ? "Approved" : "Approve"}
            </button>
          )}
          {workspace === "import" && selected && (
            <button
              className="btn"
              type="button"
              onClick={() =>
                void previewDeleteQuestion(selected.question.id).then(async (preview) => {
                  const names = preview.exams.map((exam) => exam.title).join("、");
                  const message = names
                    ? `这道题正在这些试卷里使用：${names}。仍要删除吗？`
                    : "删除这道题？可以用 ⌘Z 撤销。";
                  if (!window.confirm(message)) return;
                  const undo = await deleteQuestion(selected.question.id, preview.exams.length > 0);
                  window.dispatchEvent(new CustomEvent("apforge-undo", { detail: undo }));
                  await refresh();
                })
              }
            >
              删除
            </button>
          )}
          {workspace === "studio" && (
            <button
              className="btn-prominent"
              type="button"
              disabled={!exam}
              onClick={() => window.dispatchEvent(new Event("apforge-compile"))}
            >
              Compile Preview
            </button>
          )}
        </header>
        {error && (
          <p className="status-error error-banner" role="alert">
            {error}
          </p>
        )}
        {panelOpen && focusTask && (
          <div className="task-overlay">
            <TaskProgressPanel
              view={focusTask}
              onCancel={() => void cancel(focusTask.latest.taskId)}
              onBackground={() => setPanelOpen(false)}
              onAction={() => setPanelOpen(false)}
              onClose={() => setPanelOpen(false)}
            />
          </div>
        )}
        <div className="workspace">
        {workspace === "import" && (
          <ImportReview
            queue={queue}
            search={search}
            selected={selected}
            selectedId={selectedId}
            onSelect={setSelectedId}
            inspector={inspector}
            subjects={subjects}
            onSaved={refresh}
            onImport={() => void beginImport()}
          />
        )}
        {workspace === "bank" && (
          <QuestionBank
            search={search}
            inspector={inspector}
            subjects={subjects}
            units={units}
            onGoImport={() => setWorkspace("import")}
            onChanged={refresh}
            onAddToExam={(questionId) => {
              setPendingQuestionId(questionId);
              setWorkspace("studio");
            }}
          />
        )}
        {workspace === "studio" && (
          <ExamStudio
            inspector={inspector}
            subjects={subjects}
            examId={exam?.id ?? null}
            onExamChange={setExam}
            pendingQuestionId={pendingQuestionId}
            onPendingConsumed={() => setPendingQuestionId(null)}
            compileNonce={compileNonce}
            exportNonce={exportNonce}
          />
        )}
        {workspace === "history" && (
          <ExamHistory
            inspector={inspector}
            search={search}
            onOpenStudio={(next) => {
              setExam(next);
              setWorkspace("studio");
            }}
            onNewExam={() => {
              setExam(null);
              setWorkspace("studio");
            }}
          />
        )}
        </div>
      </div>
      {onboarding && !onboarding.complete && (
        <FirstLaunch state={onboarding} onDone={setOnboarding} />
      )}
      {helpOpen && (
        <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="help-title">
          <div className="wizard">
            <h1 id="help-title">APForge Help</h1>
            <p>Import a source, approve items into the bank, compose an exam, then compile a preview.</p>
            <ul className="help-list">
              <li>⌘I Import…</li>
              <li>⌘K Search</li>
              <li>⌘F Find in this view</li>
              <li>⌘N New Exam</li>
              <li>⌘R Compile Preview</li>
              <li>⌘, Settings…</li>
            </ul>
            <div className="wizard-actions">
              <button className="btn-prominent" type="button" onClick={() => setHelpOpen(false)}>
                Done
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function ImportReview({
  queue,
  search,
  selected,
  selectedId,
  onSelect,
  inspector,
  subjects,
  onSaved,
  onImport,
}: {
  queue: ImportQueue[];
  search: string;
  selected: ReviewItem | null;
  selectedId: number | null;
  onSelect: (id: number) => void;
  inspector: boolean;
  subjects: Subject[];
  onSaved: () => Promise<void>;
  onImport: () => void;
}) {
  const filtered = queue
    .map((group) => ({
      ...group,
      items: group.items.filter((item) =>
        `${group.import.source_name} ${item.question.stem_md}`.toLowerCase().includes(search.toLowerCase()),
      ),
    }))
    .filter((group) => group.import.source_name.toLowerCase().includes(search.toLowerCase()) || group.items.length);

  if (!queue.length) {
    return (
      <div className="empty">
        <p>Import a PDF, LaTeX file, or image set to review questions.</p>
        <button className="btn-prominent" onClick={onImport}>
          Import…
        </button>
      </div>
    );
  }

  return (
    <div className={`import-layout ${inspector ? "" : "inspector-hidden"}`}>
      <div className="pane" role="listbox" aria-label="Import queue">
        {filtered.map((group) => (
          <div key={group.import.id}>
            <div className="queue-row muted">
              {group.import.source_name}{" "}
              <span className={statusClass(group.import.status)}>{statusLabel(group.import.status)}</span>
              {group.import.error_text && (
                <div className="status-error caption">{group.import.error_text}</div>
              )}
            </div>
            <button
              className="btn"
              type="button"
              onClick={() =>
                void previewDeleteImport(group.import.id).then(async (preview) => {
                  const names = preview.exams.map((exam) => exam.title).join("、");
                  const message = names
                    ? `这次导入的题目正在这些试卷里使用：${names}。仍要删除整次导入吗？`
                    : "删除这次导入的全部题目？可以用 ⌘Z 撤销。";
                  if (!window.confirm(message)) return;
                  const undo = await deleteImport(group.import.id, preview.exams.length > 0);
                  window.dispatchEvent(new CustomEvent("apforge-undo", { detail: undo }));
                  await onSaved();
                })
              }
            >
              删除这次导入
            </button>
            {group.items.map((item, index) => (
              <button
                key={item.question.id}
                className="queue-row"
                aria-selected={selectedId === item.question.id}
                onClick={() => onSelect(item.question.id)}
                style={{ paddingLeft: 24 }}
              >
                {item.stimulus ? "Stimulus · " : ""}
                {item.question.kind.toUpperCase()} {index + 1}{" "}
                <span className={statusClass(item.question.status)}>{statusLabel(item.question.status)}</span>
              </button>
            ))}
          </div>
        ))}
      </div>
      <div className="review-split">
        <section className="preview" aria-label="Extracted preview">
          {selected ? (
            <>
              {selected.stimulus && (
                <>
                  <h2 style={{ fontSize: 15, marginTop: 0 }}>{selected.stimulus.title || "Stimulus"}</h2>
                  <div style={{ marginBottom: 12 }}>
                    <KatexPreview markdown={selected.stimulus.body_md} images={selected.stimulus.images} />
                  </div>
                </>
              )}
              <div>
                <KatexPreview markdown={selected.question.stem_md} images={selected.question.images} />
              </div>
              {selected.question.choices.map((choice) => (
                <div key={choice.key} className="choice-line">
                  <strong>{choice.key}.</strong>{" "}
                  <KatexPreview markdown={choice.text_md} images={selected.question.images} />
                </div>
              ))}
            </>
          ) : (
            <p className="muted">Select a question to review.</p>
          )}
        </section>
        <section className="editor" aria-label="LaTeX editor">
          {selected ? (
            <QuestionEditor item={selected} subjects={subjects} onSaved={onSaved} />
          ) : (
            <p className="muted">Edit the LaTeX and metadata here.</p>
          )}
        </section>
      </div>
      {inspector && selected && (
        <aside className="pane inspector-pane" aria-label="Inspector">
          <div style={{ padding: 16 }}>
            <h2 style={{ fontSize: 15, marginTop: 0 }}>Item</h2>
            <p className={statusClass(selected.question.status)}>{statusLabel(selected.question.status)}</p>
            <p className="muted">
              {selected.question.kind.toUpperCase()} · Unit {selected.question.unit || "—"} ·{" "}
              {selected.question.subject_code}
            </p>
            {selected.stimulus && (
              <p className="caption">Stimulus: {selected.stimulus.title || selected.stimulus.source_label}</p>
            )}
            {selected.question.flags.map((flag) => (
              <p key={flag} className="flag status-review">
                {flag}
              </p>
            ))}
            {selected.question.images.map((image) => (
              <p key={image.id} className="caption">
                {image.missing ? "Missing image" : image.low_resolution ? "Low-resolution image" : "Image"} ·{" "}
                {image.alt_text || image.rel_path}
                {image.width && image.height ? ` · ${image.width}×${image.height}` : ""}
              </p>
            ))}
            {!selected.question.images.length && !selected.question.flags.length && (
              <p className="caption">No figures on this item.</p>
            )}
          </div>
        </aside>
      )}
    </div>
  );
}

function QuestionEditor({
  item,
  subjects,
  onSaved,
}: {
  item: ReviewItem;
  subjects: Subject[];
  onSaved: () => Promise<void>;
}) {
  const [draft, setDraft] = useState<QuestionEdit>(toEdit(item));
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(toEdit(item));
    setMessage(null);
  }, [item.question.id]);

  async function save() {
    setMessage(null);
    try {
      await saveQuestion(draft);
      await onSaved();
      setMessage("Saved.");
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <div className="editor-actions">
        <button className="btn" type="submit">
          Save Edits
        </button>
        {message && <span className="caption">{message}</span>}
      </div>
      <label className="field">
        Stem LaTeX
        <textarea
          value={draft.stem_md}
          onChange={(e) => setDraft({ ...draft, stem_md: e.target.value })}
        />
      </label>
      {draft.kind === "mcq" &&
        draft.choices.map((choice, index) => (
          <label className="field" key={choice.key}>
            Choice {choice.key}
            <textarea
              value={choice.text_md}
              onChange={(e) => {
                const choices = draft.choices.slice();
                choices[index] = { ...choice, text_md: e.target.value };
                setDraft({ ...draft, choices });
              }}
            />
          </label>
        ))}
      <label className="field">
        Answer
        <input
          value={draft.answer_key ?? ""}
          onChange={(e) => setDraft({ ...draft, answer_key: e.target.value })}
        />
      </label>
      <label className="field">
        Scoring notes
        <textarea
          value={draft.scoring_notes_md ?? ""}
          onChange={(e) => setDraft({ ...draft, scoring_notes_md: e.target.value })}
        />
      </label>
      <label className="field">
        Subject
        <select
          value={draft.subject_id}
          onChange={(e) => setDraft({ ...draft, subject_id: Number(e.target.value) })}
        >
          {subjects.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        Kind
        <select value={draft.kind} onChange={(e) => setDraft({ ...draft, kind: e.target.value })}>
          <option value="mcq">MCQ</option>
          <option value="frq">FRQ</option>
        </select>
      </label>
      <label className="field">
        Unit
        <input value={draft.unit ?? ""} onChange={(e) => setDraft({ ...draft, unit: e.target.value })} />
      </label>
      <label className="field">
        CED tags
        <input
          value={draft.tags.join(", ")}
          onChange={(e) =>
            setDraft({
              ...draft,
              tags: e.target.value
                .split(",")
                .map((t) => t.trim())
                .filter(Boolean),
            })
          }
        />
      </label>
      <label className="field">
        Difficulty
        <input
          type="number"
          min={1}
          max={5}
          value={draft.difficulty ?? ""}
          onChange={(e) =>
            setDraft({ ...draft, difficulty: e.target.value ? Number(e.target.value) : null })
          }
        />
      </label>
      <label className="field">
        Source year
        <input
          type="number"
          value={draft.source_year ?? ""}
          onChange={(e) =>
            setDraft({ ...draft, source_year: e.target.value ? Number(e.target.value) : null })
          }
        />
      </label>
      <label className="field">
        Figure alt text
        <input
          value={draft.alt_text ?? ""}
          onChange={(e) => setDraft({ ...draft, alt_text: e.target.value })}
        />
      </label>
    </form>
  );
}

function ServiceLights() {
  const [lights, setLights] = useState<
    { service: string; light: string; friendly_message: string }[]
  >([]);
  async function refreshLights() {
    if (!inTauri()) return;
    const { invoke } = await import("@tauri-apps/api/core");
    setLights(await invoke("check_services"));
  }
  useEffect(() => {
    void refreshLights();
  }, []);
  if (!lights.length) return null;
  return (
    <div className="service-lights">
      {lights.map((item) => (
        <p key={item.service}>
          <span aria-hidden="true">{item.light === "green" ? "●" : item.light === "yellow" ? "▲" : "✕"}</span>{" "}
          {item.friendly_message}
        </p>
      ))}
      <button className="btn" type="button" onClick={() => void refreshLights()}>
        重新检测
      </button>
    </div>
  );
}

function SettingsWindow() {
  const panes = ["General", "Library", "Compile", "Search", "Accounts"] as const;
  const [pane, setPane] = useState<(typeof panes)[number]>(
    (localStorage.getItem("settings-pane") as (typeof panes)[number]) || "General",
  );
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [path, setPath] = useState("");
  const [secretName, setSecretName] = useState<"mineru_api" | "llm_api" | "embedding_api" | null>(
    null,
  );
  const [secretValue, setSecretValue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [engines, setEngines] = useState<EngineAvailability | null>(null);

  useEffect(() => {
    document.title = pane === "General" ? "APForge Settings" : pane;
    localStorage.setItem("settings-pane", pane);
  }, [pane]);

  useEffect(() => {
    if (!inTauri()) return;
    Promise.all([getSettings(), getSubjects(), libraryPath(), engineAvailability()])
      .then(([s, sub, p, eng]) => {
        setSettings(s);
        setSubjects(sub);
        setPath(p);
        setEngines(eng);
      })
      .catch((err) => setError(String(err)));
  }, []);

  async function persist(next: AppSettings) {
    setError(null);
    try {
      setSettings(await saveSettings(next));
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="settings-shell">
      <div className="settings-toolbar" role="tablist" aria-label="Settings panes">
        {panes.map((name) => (
          <button
            key={name}
            role="tab"
            aria-current={pane === name ? "page" : undefined}
            onClick={() => setPane(name)}
          >
            {name}
          </button>
        ))}
      </div>
      <div className="settings-body">
        {error && <p className="status-error">{error}</p>}
        {!settings && <p className="muted">Settings are available in the desktop app.</p>}
        {settings && pane === "General" && (
          <>
            <ServiceLights />
            <label className="field">
              Default subject
              <select
                value={settings.default_subject_id ?? ""}
                onChange={(e) =>
                  void persist({ ...settings, default_subject_id: Number(e.target.value) })
                }
              >
                {subjects.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              Adapter mode
              <select
                value={settings.adapter_mode}
                onChange={(e) => void persist({ ...settings, adapter_mode: e.target.value })}
              >
                <option value="mock">Mock</option>
                <option value="live">Live</option>
              </select>
            </label>
            {settings.adapter_mode === "live" &&
              !(settings.mineru_key_saved && settings.llm_key_saved) && (
                <p className="status-error" role="alert">
                  Live mode needs MinerU and LLM keys in Accounts. Import stays blocked until those
                  keys are saved.
                </p>
              )}
          </>
        )}
        {settings && pane === "Library" && (
          <p>
            Library folder
            <br />
            <span className="muted">{path}</span>
          </p>
        )}
        {settings && pane === "Compile" && (
          <>
            <label className="field">
              Compile engine
              <select
                value={settings.compile_engine}
                onChange={(e) => void persist({ ...settings, compile_engine: e.target.value })}
              >
                <option value="auto">Automatic (bundled Tectonic)</option>
                <option value="tectonic">Tectonic</option>
                <option value="xelatex" disabled={!engines?.xelatex}>
                  System XeLaTeX{engines?.xelatex ? "" : " (not installed)"}
                </option>
                <option value="pdflatex" disabled={!engines?.pdflatex}>
                  System pdflatex{engines?.pdflatex ? "" : " (not installed)"}
                </option>
              </select>
            </label>
            <label className="field">
              Compile timeout (seconds)
              <input
                type="number"
                min={5}
                max={600}
                value={settings.tectonic_timeout_sec}
                onChange={(e) =>
                  setSettings({ ...settings, tectonic_timeout_sec: Number(e.target.value) })
                }
                onBlur={() => void persist(settings)}
              />
            </label>
            <p className="muted">
              {engines?.tectonic
                ? "Bundled Tectonic is available. Choose system XeLaTeX when a TeX distribution is installed."
                : "Bundled Tectonic was not found. Choose system XeLaTeX if it is installed."}
            </p>
          </>
        )}
        {settings && pane === "Search" && (
          <>
            <fieldset className="field">
              <legend>Mode</legend>
              <label>
                <input
                  type="radio"
                  name="search-mode"
                  checked={settings.search_mode === "fts"}
                  onChange={() => void persist({ ...settings, search_mode: "fts" })}
                />{" "}
                Keyword
              </label>
              <label>
                <input
                  type="radio"
                  name="search-mode"
                  checked={settings.search_mode === "vector"}
                  onChange={() => void persist({ ...settings, search_mode: "vector" })}
                />{" "}
                Semantic
              </label>
              <label>
                <input
                  type="radio"
                  name="search-mode"
                  checked={settings.search_mode === "hybrid"}
                  onChange={() => void persist({ ...settings, search_mode: "hybrid" })}
                />{" "}
                Hybrid
              </label>
            </fieldset>
            <label className="field">
              Embedding model
              <select
                value={settings.embedding_model}
                onChange={(e) => {
                  const embedding_model = e.target.value;
                  const embedding_endpoint =
                    embedding_model === "nomic-embed-text" || embedding_model === "bge-m3"
                      ? "http://127.0.0.1:11434"
                      : embedding_model === "text-embedding-3-small"
                        ? "https://api.openai.com"
                        : settings.embedding_endpoint;
                  void persist({ ...settings, embedding_model, embedding_endpoint });
                }}
              >
                <option value="mock-embed">Mock embed (no key)</option>
                <option value="text-embedding-3-small">text-embedding-3-small</option>
                <option value="bge-m3">bge-m3</option>
                <option value="nomic-embed-text">nomic-embed-text</option>
                <option value="MiniLM local">MiniLM local</option>
              </select>
            </label>
            <label className="field">
              Embedding endpoint
              <input
                value={settings.embedding_endpoint}
                onChange={(e) => setSettings({ ...settings, embedding_endpoint: e.target.value })}
                onBlur={() => void persist(settings)}
              />
            </label>
            <p className="caption">
              Cloud models use an OpenAI-compatible /v1/embeddings endpoint. Local Ollama uses
              http://127.0.0.1:11434. Mock mode searches without a key.
            </p>
          </>
        )}
        {settings && pane === "Accounts" && (
          <>
            <label className="field">
              MinerU endpoint
              <input
                value={settings.mineru_endpoint}
                onChange={(e) => setSettings({ ...settings, mineru_endpoint: e.target.value })}
                onBlur={() => void persist(settings)}
              />
            </label>
            <label className="field">
              MinerU mode
              <select
                value={settings.mineru_mode}
                onChange={(e) => void persist({ ...settings, mineru_mode: e.target.value })}
              >
                <option value="cloud">Cloud API v4</option>
                <option value="custom">Custom or local endpoint</option>
              </select>
            </label>
            <p className="field">
              MinerU API key
              <span className="muted">
                {settings.mineru_key_saved ? "Key saved in Keychain" : "No key saved"}
              </span>
            </p>
            <p className="field">
              LLM API key
              <span className="muted">{settings.llm_key_saved ? "Key saved in Keychain" : "No key saved"}</span>
            </p>
            <p className="field">
              Embedding API key
              <span className="muted">
                {settings.embedding_key_saved ? "Key saved in Keychain" : "No key saved"}
              </span>
            </p>
            <label className="field">
              LLM endpoint
              <input
                value={settings.llm_endpoint}
                onChange={(e) => setSettings({ ...settings, llm_endpoint: e.target.value })}
                onBlur={() => void persist(settings)}
              />
            </label>
            <label className="field">
              LLM model
              <input
                value={settings.llm_model}
                onChange={(e) => setSettings({ ...settings, llm_model: e.target.value })}
                onBlur={() => void persist(settings)}
              />
            </label>
            <button className="btn" onClick={() => setSecretName("mineru_api")}>
              Set MinerU Key…
            </button>{" "}
            <button className="btn" onClick={() => void removeSecret("mineru_api").then(setSettings)}>
              Remove MinerU Key
            </button>
            <div style={{ height: 8 }} />
            <button className="btn" onClick={() => setSecretName("llm_api")}>
              Set LLM Key…
            </button>{" "}
            <button className="btn" onClick={() => void removeSecret("llm_api").then(setSettings)}>
              Remove LLM Key
            </button>
            <div style={{ height: 8 }} />
            <button className="btn" onClick={() => setSecretName("embedding_api")}>
              Set Embedding Key…
            </button>{" "}
            <button className="btn" onClick={() => void removeSecret("embedding_api").then(setSettings)}>
              Remove Embedding Key
            </button>
            {secretName && (
              <form
                className="field"
                onSubmit={(e) => {
                  e.preventDefault();
                  void setSecret(secretName, secretValue).then((next) => {
                    setSettings(next);
                    setSecretName(null);
                    setSecretValue("");
                  });
                }}
              >
                <label>
                  {secretName === "mineru_api"
                    ? "MinerU key"
                    : secretName === "embedding_api"
                      ? "Embedding key"
                      : "LLM key"}
                  <input
                    type="password"
                    autoComplete="off"
                    value={secretValue}
                    onChange={(e) => setSecretValue(e.target.value)}
                  />
                </label>
                <button className="btn-prominent" type="submit">
                  Save Key
                </button>
              </form>
            )}
          </>
        )}
      </div>
    </div>
  );
}

function toEdit(item: ReviewItem): QuestionEdit {
  return {
    id: item.question.id,
    subject_id: item.question.subject_id,
    kind: item.question.kind,
    stem_md: item.question.stem_md,
    choices: item.question.choices,
    answer_key: item.question.answer_key,
    scoring_notes_md: item.question.scoring_notes_md,
    explanation_md: item.question.explanation_md,
    unit: item.question.unit,
    skill: item.question.skill,
    difficulty: item.question.difficulty,
    tags: item.question.tags.filter((tag) => tag !== "missing-image" && tag !== "low-resolution"),
    source_year: item.question.source_year,
    alt_text: item.question.images[0]?.alt_text ?? "",
  };
}

function statusLabel(status: string): string {
  if (status === "needs_review") return "Needs Review";
  if (status === "approved" || status === "done") return "Approved";
  if (status === "failed") return "Failed";
  if (status === "running") return "Running";
  if (status === "queued") return "Queued";
  if (status === "draft") return "Draft";
  if (status === "archived") return "Archived";
  return status.replace(/_/g, " ");
}

function statusClass(status: string): string {
  if (status === "failed") return "status-error";
  if (status === "approved" || status === "done") return "status-ok";
  return "status-review";
}
