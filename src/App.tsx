import { useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  approveQuestion,
  bankUnits,
  getOnboarding,
  getSettings,
  getReviewQueue,
  getSubjects,
  getUiState,
  saveUiState,
  startImport,
  waitForTask,
  previewDeleteImport,
  deleteImport,
  restoreDeleted,
  previewDeleteQuestion,
  deleteQuestion,
  inTauri,
  onImportProgress,
  onMenu,
  pickImportFile,
  saveQuestion,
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
import { SettingsWindow } from "./SettingsWindow";
import type {
  ExamRecord,
  ImportProgress,
  ImportQueue,
  OnboardingState,
  QuestionEdit,
  ReviewItem,
  Subject,
  Workspace,
} from "./types";
import { copy, glossary, kindLabel, statusLabel, subjectLabel } from "./copy/zh-Hans";

const WORKSPACES: { id: Workspace; label: string; icon: string }[] = [
  { id: "import", label: glossary.importReview, icon: "tray" },
  { id: "bank", label: glossary.questionBank, icon: "books" },
  { id: "studio", label: glossary.examStudio, icon: "doc" },
  { id: "history", label: glossary.examHistory, icon: "clock" },
];

function Glyph({ name }: { name: string }) {
  const paths: Record<string, string> = {
    tray: "M3 8.5 5 4h6l2 4.5V13H3V8.5Zm0 0h3l1 1.5h2L10 8.5h3",
    books: "M3 3.5h3.2v9H3.2A.7.7 0 0 1 2.5 11.8V4.2A.7.7 0 0 1 3 3.5Zm4.2 0H10v9H7.2V3.5Zm3.8.4 2.2-.6 1.6 8.4-2.2.6-1.6-8.4Z",
    doc: "M4 2.5h5.2L12.5 6v7.5H4V2.5Zm5 0V6h3.3",
    clock: "M8 2.8a5.2 5.2 0 1 1 0 10.4A5.2 5.2 0 0 1 8 2.8Zm0 2.2v3.2l2.2 1.3",
    sidebar: "M2.5 3.5h11v9h-11v-9Zm3.2 0v9",
    inspector: "M2.5 3.5h11v9h-11v-9Zm7.3 0v9",
  };
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.3">
      <path d={paths[name] ?? paths.doc} />
    </svg>
  );
}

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
  const [sampleMode, setSampleMode] = useState(false);
  const [sampleBanner, setSampleBanner] = useState(() => localStorage.getItem("sample-banner") !== "hidden");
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
      setError(copy.desktopOnly);
      return;
    }
    refresh().catch((err) => setError(String(err)));
    getOnboarding()
      .then(setOnboarding)
      .catch((err) => setError(String(err)));
    getSettings()
      .then((settings) => setSampleMode(settings.adapter_mode === "mock"))
      .catch(() => undefined);
    getUiState()
      .then(async (state) => {
        if (state.workspace === "import" || state.workspace === "bank" || state.workspace === "studio" || state.workspace === "history") {
          setWorkspace(state.workspace);
        }
        if (state.examId) {
          const { getExam } = await import("./api");
          const restored = await getExam(state.examId).catch(() => null);
          if (restored) setExam(restored);
        }
      })
      .catch(() => undefined);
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
      ? glossary.importReview
      : workspace === "bank"
        ? glossary.questionBank
        : workspace === "studio"
          ? exam?.title || glossary.examStudio
          : glossary.examHistory;

  useEffect(() => {
    void saveUiState(workspace, exam?.id ?? null);
  }, [workspace, exam?.id]);

  useEffect(() => {
    document.title = title;
    if (inTauri()) {
      void getCurrentWindow().setTitle(title);
    }
  }, [title]);

  return (
    <div className={`app-shell ${sidebar ? "" : "sidebar-hidden"}`}>
      {sidebar && (
        <nav className="sidebar" aria-label={copy.workspaces}>
          {WORKSPACES.map((item) => (
            <button
              key={item.id}
              aria-current={workspace === item.id ? "page" : undefined}
              onClick={() => setWorkspace(item.id)}
            >
              <Glyph name={item.icon} />
              {item.label}
            </button>
          ))}
        </nav>
      )}
      <div className="main-col">
        <header className="toolbar">
          <button
            className="btn icon-btn"
            aria-label={sidebar ? copy.hideSidebar : copy.showSidebar}
            title={sidebar ? copy.hideSidebar : copy.showSidebar}
            onClick={() => setSidebar((v) => !v)}
          >
            <Glyph name="sidebar" />
          </button>
          <h1>{title}</h1>
          {workspace === "import" && (
            <button className="btn" onClick={() => void beginImport()} disabled={busy}>
              {glossary.importExam}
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
                ? copy.searchImports
                : workspace === "bank"
                  ? copy.searchQuestions
                  : copy.search
            }
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            aria-label={copy.search}
          />
          <button
            className="btn icon-btn"
            aria-label={inspector ? copy.hideInspector : copy.showInspector}
            title={inspector ? copy.hideInspector : copy.showInspector}
            onClick={() => setInspector((v) => !v)}
          >
            <Glyph name="inspector" />
          </button>
          {workspace === "import" && (
            <button
              className="btn-prominent"
              onClick={() => void approveSelected()}
              disabled={!selected || selected.question.status === "approved"}
            >
              {selected?.question.status === "approved" ? glossary.approved : glossary.approve}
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
              {glossary.compilePreview}
            </button>
          )}
        </header>
        {sampleMode && sampleBanner && onboarding?.complete && (
          <p className="sample-banner" role="status">
            正在使用示例题库
            <button
              className="btn"
              type="button"
              onClick={() => {
                void import("./api").then(({ openSettingsWindow }) => openSettingsWindow());
              }}
            >
              连接我的服务
            </button>
            <button
              className="btn"
              type="button"
              aria-label="关闭示例题提示"
              onClick={() => {
                localStorage.setItem("sample-banner", "hidden");
                setSampleBanner(false);
              }}
            >
              关闭
            </button>
          </p>
        )}
        {error && (
          <p className="status-error error-banner" role="alert">
            {error}
            <button className="btn" type="button" onClick={() => setError(null)}>
              关闭
            </button>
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
        <FirstLaunch
          state={onboarding}
          onDone={(next) => {
            setOnboarding(next);
            setSampleMode(next.adapter_mode === "mock");
          }}
          onImportPath={(path) => {
            void startImport(path).then((handle) => {
              setPanelOpen(true);
              return waitForTask(handle.taskId).then(() => refresh());
            });
          }}
        />
      )}
      {helpOpen && (
        <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="help-title">
          <div className="wizard">
            <h1 id="help-title">{copy.helpTitle}</h1>
            <p>{copy.helpBody}</p>
            <ul className="help-list">
              <li>⌘I 导入试卷…</li>
              <li>⌘K 搜索</li>
              <li>⌘F 在当前页查找</li>
              <li>⌘N 新建试卷</li>
              <li>⌘R 生成预览</li>
              <li>⌘, 设置…</li>
            </ul>
            <div className="wizard-actions">
              <button className="btn-prominent" type="button" onClick={() => setHelpOpen(false)}>
                {copy.done}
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
        <p>{copy.importEmpty}</p>
        <button className="btn-prominent" onClick={onImport}>
          {copy.chooseFile}
        </button>
      </div>
    );
  }

  return (
    <div className={`import-layout ${inspector ? "" : "inspector-hidden"}`}>
      <div className="pane" role="listbox" aria-label={copy.importQueue}>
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
                {item.stimulus ? `${glossary.stimulusGroup} · ` : ""}
                {kindLabel(item.question.kind)} {index + 1}{" "}
                <span className={statusClass(item.question.status)}>{statusLabel(item.question.status)}</span>
              </button>
            ))}
          </div>
        ))}
      </div>
      <div className="review-split">
        <section className="preview" aria-label={copy.preview}>
          {selected ? (
            <>
              {selected.stimulus && (
                <>
                  <h2 style={{ fontSize: 15, marginTop: 0 }}>{selected.stimulus.title || copy.stimulus}</h2>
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
            <p className="muted">{copy.selectQuestion}</p>
          )}
        </section>
        <section className="editor" aria-label={copy.editor}>
          {selected ? (
            <QuestionEditor item={selected} subjects={subjects} onSaved={onSaved} />
          ) : (
            <p className="muted">{copy.editHint}</p>
          )}
        </section>
      </div>
      {inspector && selected && (
        <aside className="pane inspector-pane" aria-label={copy.inspector}>
          <div style={{ padding: 16 }}>
            <h2 style={{ fontSize: 15, marginTop: 0 }}>{copy.item}</h2>
            <p className={statusClass(selected.question.status)}>{statusLabel(selected.question.status)}</p>
            <p className="muted">
              {kindLabel(selected.question.kind)} · 第 {selected.question.unit || "—"} 单元 ·{" "}
              {subjectLabel(selected.question.subject_code, selected.question.subject_code)}
            </p>
            {selected.stimulus && (
              <p className="caption">{copy.stimulus}：{selected.stimulus.title || selected.stimulus.source_label}</p>
            )}
            {selected.question.flags.map((flag) => (
              <p key={flag} className="flag status-review">
                {flag}
              </p>
            ))}
            {selected.question.images.map((image) => (
              <p key={image.id} className="caption">
                {image.missing ? copy.missingImage : image.low_resolution ? copy.lowResImage : copy.image} ·{" "}
                {image.alt_text || image.rel_path}
                {image.width && image.height ? ` · ${image.width}×${image.height}` : ""}
              </p>
            ))}
            {!selected.question.images.length && !selected.question.flags.length && (
              <p className="caption">{copy.noFigures}</p>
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
      setMessage(copy.saved);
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
          {copy.saveEdits}
        </button>
        {message && <span className="caption">{message}</span>}
      </div>
      <label className="field">
        {copy.stem}
        <textarea
          value={draft.stem_md}
          onChange={(e) => setDraft({ ...draft, stem_md: e.target.value })}
        />
      </label>
      {draft.kind === "mcq" &&
        draft.choices.map((choice, index) => (
          <label className="field" key={choice.key}>
            {copy.choice} {choice.key}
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
        {copy.answer}
        <input
          value={draft.answer_key ?? ""}
          onChange={(e) => setDraft({ ...draft, answer_key: e.target.value })}
        />
      </label>
      <label className="field">
        {copy.scoringNotes}
        <textarea
          value={draft.scoring_notes_md ?? ""}
          onChange={(e) => setDraft({ ...draft, scoring_notes_md: e.target.value })}
        />
      </label>
      <label className="field">
        {copy.subject}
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
        {copy.kind}
        <select value={draft.kind} onChange={(e) => setDraft({ ...draft, kind: e.target.value })}>
          <option value="mcq">{glossary.mcq}</option>
          <option value="frq">{glossary.frq}</option>
        </select>
      </label>
      <label className="field">
        {copy.unit}
        <input value={draft.unit ?? ""} onChange={(e) => setDraft({ ...draft, unit: e.target.value })} />
      </label>
      <label className="field">
        {copy.tags}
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
        {copy.difficulty}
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
        {copy.sourceYear}
        <input
          type="number"
          value={draft.source_year ?? ""}
          onChange={(e) =>
            setDraft({ ...draft, source_year: e.target.value ? Number(e.target.value) : null })
          }
        />
      </label>
      <label className="field">
        {copy.altText}
        <input
          value={draft.alt_text ?? ""}
          onChange={(e) => setDraft({ ...draft, alt_text: e.target.value })}
        />
      </label>
    </form>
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

function statusClass(status: string): string {
  if (status === "failed") return "status-error";
  if (status === "approved" || status === "done") return "status-ok";
  return "status-review";
}
