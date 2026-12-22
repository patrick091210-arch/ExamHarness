import { useEffect, useRef, useState } from "react";
import type { TaskView } from "./useTasks";
import type { SuggestedAction, TaskStatus } from "./types";

const STATUS_WORD: Record<TaskStatus, string> = {
  pending: "等待开始",
  running: "进行中",
  retrying: "正在重试",
  completed: "已完成",
  failed: "未完成",
  cancelled: "已取消",
};

const NODE: Record<string, string> = {
  pending: "○",
  running: "◉",
  retrying: "↻",
  completed: "✓",
  failed: "✕",
  cancelled: "–",
};

export function TaskProgressPanel({
  view,
  onCancel,
  onBackground,
  onAction,
  onClose,
}: {
  view: TaskView;
  onCancel: () => void;
  onBackground: () => void;
  onAction: (action: SuggestedAction) => void;
  onClose: () => void;
}) {
  const { latest, activity, shownPct } = view;
  const [details, setDetails] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const primaryRef = useRef<HTMLButtonElement>(null);
  const terminal = ["completed", "failed", "cancelled"].includes(latest.status);
  const indeterminate =
    (latest.status === "running" || latest.status === "retrying") &&
    latest.totalItems == null &&
    latest.progressPct < 100;

  useEffect(() => {
    if (latest.status === "completed") primaryRef.current?.focus();
  }, [latest.status]);

  const keyHandlerRef = useRef<(event: KeyboardEvent) => void>(() => {});
  keyHandlerRef.current = (event: KeyboardEvent) => {
    if (event.key === "Escape" && !terminal) {
      event.preventDefault();
      onBackground();
    }
    if ((event.metaKey || event.ctrlKey) && event.key === "." && !terminal) {
      event.preventDefault();
      requestCancel();
    }
  };
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => keyHandlerRef.current(event);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  function requestCancel() {
    if (latest.progressPct > 5 && latest.status !== "pending") setConfirm(true);
    else onCancel();
  }

  const stages = stageList(latest.totalStages, latest.taskType);

  return (
    <section className="task-panel" aria-labelledby="task-panel-title">
      <header className="task-panel-head">
        <h2 id="task-panel-title">{titleFor(latest.status, latest.stageLabel)}</h2>
        {!terminal && (
          <button className="btn" type="button" onClick={onBackground}>
            在后台运行
          </button>
        )}
      </header>

      <ol className="task-stages">
        {stages.map((stage, index) => {
          const state = nodeState(index, latest.stageIndex, latest.status);
          return (
            <li key={stage.id} aria-current={index === latest.stageIndex ? "step" : undefined}>
              <span className={`task-node task-node-${state}`} aria-hidden="true">
                {NODE[state]}
              </span>
              <span>{stage.label}</span>
              <span className="sr-only">{STATUS_WORD[state as TaskStatus] ?? state}</span>
            </li>
          );
        })}
      </ol>

      <p className="task-stage-line">
        <span>
          {latest.stageLabel}
          {latest.currentItem != null && latest.totalItems != null
            ? ` · 第 ${latest.currentItem} / ${latest.totalItems} ${latest.itemUnit ?? ""}`
            : ""}
          {latest.status === "retrying" && latest.attempt
            ? ` · 第 ${latest.attempt}/${latest.maxAttempts ?? "?"} 次`
            : ""}
        </span>
        <span className="caption">{formatElapsed(latest.elapsedMs)}</span>
      </p>

      {latest.status !== "cancelled" && (
        <div
          className={`task-bar ${indeterminate ? "task-bar-indeterminate" : ""} task-bar-${latest.status}`}
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={indeterminate ? undefined : Math.round(shownPct)}
          aria-valuetext={
            indeterminate
              ? latest.liveMessage
              : `${latest.stageLabel}，${Math.round(shownPct)}%`
          }
          aria-busy={latest.status === "running" || latest.status === "retrying"}
        >
          <span style={{ width: indeterminate ? "30%" : `${shownPct}%` }} />
        </div>
      )}

      <p className="task-live" role={latest.status === "failed" ? "alert" : "status"}>
        {latest.recoverableError?.friendlyMessage ?? latest.liveMessage}
      </p>

      {latest.summary && (
        <div className="task-summary">
          <p>{latest.summary.headline}</p>
          <ul>
            {latest.summary.stats.map((stat) => (
              <li key={`${stat.label}-${stat.value}`} className={stat.tone ? `status-${stat.tone === "ok" ? "ok" : stat.tone === "error" ? "error" : "review"}` : undefined}>
                {stat.label} {stat.value}
              </li>
            ))}
          </ul>
        </div>
      )}

      {activity.length > 0 && (
        <ul className="task-activity" aria-label="最近动态">
          {activity
            .slice(-5)
            .reverse()
            .map((line) => (
              <li key={line}>{line}</li>
            ))}
        </ul>
      )}

      <details className="task-details" open={details} onToggle={(e) => setDetails((e.target as HTMLDetailsElement).open)}>
        <summary>技术详情</summary>
        <pre>
          {`任务 ${latest.taskId}\n阶段 ${latest.stageId} · ${latest.status} · ${Math.round(latest.progressPct)}%\n${latest.technicalDetail ?? "—"}`}
        </pre>
      </details>

      <div className="task-actions">
        {latest.status === "failed" && latest.recoverableError && (
          <>
            <button
              className="btn-prominent"
              type="button"
              onClick={() => onAction(latest.recoverableError!.suggestedAction)}
            >
              {latest.recoverableError.suggestedAction.label}
            </button>
            {latest.recoverableError.secondaryAction && (
              <button
                className="btn"
                type="button"
                onClick={() => onAction(latest.recoverableError!.secondaryAction!)}
              >
                {latest.recoverableError.secondaryAction.label}
              </button>
            )}
          </>
        )}
        {latest.status === "completed" &&
          (latest.summary?.nextActions ?? []).map((action, index) => (
            <button
              key={action.id}
              ref={index === 0 ? primaryRef : undefined}
              className={index === 0 ? "btn-prominent" : "btn"}
              type="button"
              onClick={() => onAction(action)}
            >
              {action.label}
            </button>
          ))}
        {terminal && latest.recoverableError?.suggestedAction.id !== "wait_more" ? (
          <button className="btn" type="button" onClick={onClose}>
            关闭
          </button>
        ) : (
          <button className="btn" type="button" onClick={requestCancel}>
            取消
          </button>
        )}
      </div>

      {confirm && (
        <div className="wizard-backdrop" role="alertdialog" aria-labelledby="cancel-title" aria-modal="true">
          <div className="wizard">
            <h1 id="cancel-title">要取消这项任务吗？</h1>
            <p>已经完成的部分不会保存。</p>
            <div className="wizard-actions">
              <button className="btn" type="button" onClick={() => setConfirm(false)}>
                继续
              </button>
              <button
                className="btn-prominent"
                type="button"
                onClick={() => {
                  setConfirm(false);
                  onCancel();
                }}
              >
                取消任务
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

function titleFor(status: TaskStatus, stage: string): string {
  if (status === "completed") return "已完成";
  if (status === "failed") return "没有完成";
  if (status === "cancelled") return "已取消";
  if (status === "pending") return "等待开始";
  return stage;
}

function nodeState(index: number, current: number, status: TaskStatus): string {
  if (status === "cancelled" && index >= current) return index === current ? "cancelled" : "pending";
  if (status === "failed" && index === current) return "failed";
  if (status === "completed" || index < current) return "completed";
  if (index === current) return status === "retrying" ? "retrying" : "running";
  return "pending";
}

function stageList(total: number, taskType: string): { id: string; label: string }[] {
  if (taskType === "import_parse") {
    return [
      { id: "upload", label: "上传" },
      { id: "recognize", label: "识别" },
      { id: "figures", label: "配图" },
      { id: "split", label: "拆题" },
      { id: "index", label: "索引" },
      { id: "ready", label: "完成" },
    ].slice(0, total);
  }
  if (taskType === "exam_compose") {
    return [
      { id: "understand", label: "理解" },
      { id: "retrieve", label: "检索" },
      { id: "balance", label: "平衡" },
      { id: "check", label: "校验" },
      { id: "typeset", label: "排版" },
      { id: "done", label: "完成" },
    ].slice(0, total);
  }
  if (taskType === "pdf_export") {
    return [
      { id: "ensure", label: "确认排版" },
      { id: "write", label: "写入 PDF" },
      { id: "done", label: "导出完成" },
    ].slice(0, total);
  }
  if (taskType === "index_embed") {
    return [
      { id: "prepare", label: "检查题目" },
      { id: "embed", label: "生成向量" },
      { id: "done", label: "索引完成" },
    ].slice(0, total);
  }
  return Array.from({ length: total }, (_, i) => ({ id: String(i), label: `步骤 ${i + 1}` }));
}

function formatElapsed(ms: number): string {
  const sec = Math.max(0, Math.round(ms / 1000));
  if (sec < 60) return `${sec} 秒`;
  return `${Math.floor(sec / 60)} 分 ${sec % 60} 秒`;
}
