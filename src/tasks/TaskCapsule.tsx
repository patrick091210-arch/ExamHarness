import type { TaskView } from "./useTasks";

export function TaskCapsule({
  views,
  onOpen,
}: {
  views: TaskView[];
  onOpen: () => void;
}) {
  if (!views.length) return null;
  const active = views.filter((v) => !["completed", "failed", "cancelled"].includes(v.latest.status));
  const failed = views.find((v) => v.latest.status === "failed");
  const done = views.find((v) => v.latest.status === "completed");
  const lead = active[0] ?? failed ?? done ?? views[0];
  const pct = Math.round(lead.shownPct);
  let label = `${shortName(lead.latest.taskType)} ${pct}%`;
  let tone = "running";
  if (active.length > 1) label = `${active.length} 项任务`;
  else if (!active.length && failed) {
    label = `${shortName(failed.latest.taskType)}未完成`;
    tone = "failed";
  } else if (!active.length && done) {
    label = `${shortName(done.latest.taskType)}完成`;
    tone = "done";
  } else if (lead.latest.status === "retrying") {
    label = `修复中 ${lead.latest.attempt ?? ""}/${lead.latest.maxAttempts ?? ""}`;
    tone = "retrying";
  } else if (lead.latest.totalItems == null && lead.latest.status === "running") {
    label = `${shortName(lead.latest.taskType)}中…`;
  }

  return (
    <button
      type="button"
      className={`task-capsule task-capsule-${tone}`}
      onClick={onOpen}
      aria-label={`任务进度：${label}，点按查看详情`}
    >
      <span className="task-capsule-ring" aria-hidden="true" style={{ ["--pct" as string]: `${pct}%` }} />
      <span>{label}</span>
    </button>
  );
}

function shortName(taskType: string): string {
  if (taskType === "import_parse") return "导入";
  if (taskType === "index_embed") return "索引";
  if (taskType === "exam_compose") return "组卷";
  if (taskType === "pdf_export") return "导出";
  return "任务";
}
