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
  continueWait,
  openSettingsWindow,
  restoreDeleted,
  previewDeleteQuestion,
  deleteQuestion,
  inTauri,
  onImportProgress,
  onMenu,
  pickImportFile,
} from "./api";
import { TaskCapsule } from "./tasks/TaskCapsule";
import { TaskGallery } from "./tasks/TaskGallery";
import { TaskProgressPanel } from "./tasks/TaskProgressPanel";
import { useTasks } from "./tasks/useTasks";
import { ExamHistory } from "./ExamHistory";
import { ExamStudio } from "./ExamStudio";
import { FirstLaunch } from "./FirstLaunch";
import { QuestionBank } from "./QuestionBank";
import { SettingsWindow } from "./SettingsWindow";
import { ImportReview } from "./ImportReview";
import type {
  ExamRecord,
  ImportProgress,
  ImportQueue,
  OnboardingState,
  Subject,
  Workspace,
} from "./types";
import { copy, glossary } from "./copy/zh-Hans";
import { RepairChangeSheet, type RepairChange } from "./RepairChangeSheet";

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
  const [repairChange, setRepairChange] = useState<RepairChange | null>(null);
  useEffect(() => {
    const open = () => setPanelOpen(true);
    window.addEventListener("apforge-task-open", open);
    return () => window.removeEventListener("apforge-task-open", open);
  }, []);
  const undoRef = useRef<import("./api").DeleteUndo | null>(null);
  const onboardingCompleteRef = useRef(false);
  onboardingCompleteRef.current = Boolean(onboarding?.complete);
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
  const [dismissedTasks, setDismissedTasks] = useState<string[]>([]);
  const [uiZoom, setUiZoom] = useState(() => {
    const stored = Number(localStorage.getItem("ui-zoom") || "1");
    return Number.isFinite(stored) ? Math.min(2, Math.max(1, stored)) : 1;
  });
  useEffect(() => {
    document.documentElement.style.zoom = String(uiZoom);
    localStorage.setItem("ui-zoom", String(uiZoom));
  }, [uiZoom]);
  useEffect(() => {
    const onZoom = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey)) return;
      if (event.key === "=" || event.key === "+") {
        event.preventDefault();
        setUiZoom((value) => Math.min(2, Math.round((value + 0.25) * 100) / 100));
      } else if (event.key === "-") {
        event.preventDefault();
        setUiZoom((value) => Math.max(1, Math.round((value - 0.25) * 100) / 100));
      } else if (event.key === "0") {
        event.preventDefault();
        setUiZoom(1);
      }
    };
    window.addEventListener("keydown", onZoom);
    return () => window.removeEventListener("keydown", onZoom);
  }, []);
  const taskViews = Object.values(tasks);
  const newest = (views: typeof taskViews) =>
    views.slice().sort((a, b) => b.updatedAt - a.updatedAt)[0];
  const focusTask =
    newest(taskViews.filter((view) => !["completed", "failed", "cancelled"].includes(view.latest.status))) ??
    newest(
      taskViews.filter(
        (view) =>
          (view.latest.status === "failed" ||
            view.latest.status === "completed" ||
            view.latest.status === "cancelled") &&
          !dismissedTasks.includes(view.latest.taskId),
      ),
    );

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
    if (id === "zoom_in") setUiZoom((value) => Math.min(2, Math.round((value + 0.25) * 100) / 100));
    if (id === "zoom_out") setUiZoom((value) => Math.max(1, Math.round((value - 0.25) * 100) / 100));
    if (id === "zoom_reset") setUiZoom(1);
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
    let stopDrop: (() => void) | undefined;
    if (inTauri()) {
      void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent((event) => {
          if (event.payload.type === "over") setDragging(true);
          if (event.payload.type === "leave") setDragging(false);
          if (event.payload.type === "drop") {
            setDragging(false);
            const path = event.payload.paths[0];
            if (path && onboardingCompleteRef.current) void beginImport(path);
          }
        }).then((fn) => {
          stopDrop = fn;
        }),
      );
    }
    return () => {
      stopProgress?.();
      stopMenu?.();
      stopDrop?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const [dragging, setDragging] = useState(false);
  const [duplicate, setDuplicate] = useState<{ path: string; importId: number } | null>(null);

  async function beginImport(path?: string, force = false) {
    if (onboarding && !onboarding.complete) return;
    setError(null);
    const chosen = path ?? (await pickImportFile());
    if (!chosen) return;
    setBusy(true);
    try {
      const handle = await startImport(chosen, force);
      setPanelOpen(true);
      await waitForTask(handle.taskId);
      await refresh();
      setWorkspace("import");
    } catch (err) {
      const text = String(err).replace(/^Error:\s*/, "");
      const match = text.match(/duplicate import (\d+)/);
      if (match) setDuplicate({ path: chosen, importId: Number(match[1]) });
      else if (!text.includes("已取消")) setError(text);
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
          <TaskCapsule
            views={taskViews}
            onOpen={() => {
              const latest = newest(taskViews);
              if (latest) {
                setDismissedTasks((ids) => ids.filter((id) => id !== latest.latest.taskId));
              }
              setPanelOpen(true);
            }}
          />
          {workspace !== "bank" && (
          <input
            ref={searchRef}
            type="search"
            placeholder={workspace === "import" ? copy.searchImports : copy.search}
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            aria-label={copy.search}
          />
          )}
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
              onAction={(action) => {
                const taskId = focusTask.latest.taskId;
                if (action.id === "wait_more") {
                  void continueWait(taskId);
                  return;
                }
                if (action.id === "recheck" || action.id === "retry") {
                  setPanelOpen(false);
                  void beginImport();
                  return;
                }
                if (action.id === "open_settings" || action.id === "update_key") {
                  void openSettingsWindow();
                  return;
                }
                if (action.id === "start_review" || action.id === "approve_clean") {
                  setPanelOpen(false);
                  setWorkspace("import");
                  void refresh();
                  return;
                }
                if (action.id === "reveal_in_finder" || action.id === "open_file") {
                  const path = focusTask.latest.summary?.stats.find((stat) => stat.label === "位置")?.value;
                  if (path) {
                    void import("@tauri-apps/plugin-opener").then(({ revealItemInDir }) => revealItemInDir(path));
                  }
                  return;
                }
                if (action.id === "export_student" || action.id === "export_teacher") {
                  setPanelOpen(false);
                  setWorkspace("studio");
                  setExportNonce((n) => n + 1);
                  return;
                }
                if (action.id === "view_change") {
                  setRepairChange({
                    questionNumber: (action.payload?.questionNumber as number | null) ?? null,
                    before: String(action.payload?.before ?? ""),
                    after: String(action.payload?.after ?? ""),
                  });
                  return;
                }
                setPanelOpen(false);
              }}
              onClose={() => {
                setDismissedTasks((ids) =>
                  ids.includes(focusTask.latest.taskId) ? ids : [...ids, focusTask.latest.taskId],
                );
                setPanelOpen(false);
              }}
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
            dragging={dragging}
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
          onState={(next) => setOnboarding(next)}
          onImportPath={(path) => {
            void startImport(path).then((handle) => {
              setPanelOpen(true);
              return waitForTask(handle.taskId).then(() => refresh());
            });
          }}
        />
      )}
      {duplicate && (
        <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="dup-title">
          <div className="wizard">
            <h1 id="dup-title">这份文件已经导入过</h1>
            <p>同一份文件已经在题库里。可以打开那次导入，或仍然再导入一次。</p>
            <div className="wizard-actions">
              <button className="btn" type="button" onClick={() => setDuplicate(null)}>
                取消
              </button>
              <button
                className="btn"
                type="button"
                onClick={() => {
                  setWorkspace("import");
                  setDuplicate(null);
                }}
              >
                打开那次导入
              </button>
              <button
                className="btn-prominent"
                type="button"
                onClick={() => {
                  const path = duplicate.path;
                  setDuplicate(null);
                  void beginImport(path, true);
                }}
              >
                仍然导入
              </button>
            </div>
          </div>
        </div>
      )}
      {repairChange && <RepairChangeSheet change={repairChange} onClose={() => setRepairChange(null)} />}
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
