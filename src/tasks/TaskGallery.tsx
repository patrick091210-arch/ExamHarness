import { TaskCapsule } from "./TaskCapsule";
import { TaskProgressPanel } from "./TaskProgressPanel";
import type { TaskView } from "./useTasks";
import type { TaskProgressEvent, TaskStatus } from "./types";

function event(partial: Partial<TaskProgressEvent> & { status: TaskStatus; stageIndex: number }): TaskView {
  const latest: TaskProgressEvent = {
    taskId: "gallery",
    taskType: "import_parse",
    seq: 1,
    stageId: "figures",
    stageLabel: "提取高清配图",
    totalStages: 6,
    progressPct: 46,
    currentItem: 14,
    totalItems: 31,
    itemUnit: "张图",
    liveMessage: "正在处理第 9 页的速度-时间图像",
    elapsedMs: 72000,
    ...partial,
  };
  return {
    latest,
    activity: ["第 9 页：找到 2 张图表", "第 8 页识别完成", "识别服务开始处理（共 18 页）"],
    shownPct: latest.progressPct,
  };
}

const CASES: { name: string; view: TaskView }[] = [
  { name: "运行中", view: event({ status: "running", stageIndex: 2 }) },
  {
    name: "重试",
    view: event({
      status: "retrying",
      stageIndex: 4,
      taskType: "exam_compose",
      stageId: "typeset",
      stageLabel: "生成高清 PDF 试卷",
      attempt: 1,
      maxAttempts: 3,
      liveMessage: "第 5 题公式有误，正在自动修复（第 1/3 次）",
      progressPct: 78,
      currentItem: undefined,
      totalItems: undefined,
    }),
  },
  {
    name: "失败",
    view: event({
      status: "failed",
      stageIndex: 1,
      stageId: "recognize",
      stageLabel: "识别页面文字与图表",
      progressPct: 22,
      liveMessage: "还没有连接文档识别服务。",
      recoverableError: {
        code: "mineru.key_missing",
        friendlyMessage: "还没有连接文档识别服务。",
        suggestedAction: { id: "open_settings", label: "去连接" },
        secondaryAction: { id: "use_demo", label: "先用示例题体验" },
      },
    }),
  },
  {
    name: "完成",
    view: event({
      status: "completed",
      stageIndex: 5,
      stageId: "ready",
      stageLabel: "准备就绪",
      progressPct: 100,
      liveMessage: "准备就绪",
      summary: {
        headline: "导入完成 · 24 道题",
        stats: [
          { label: "正常", value: "20", tone: "ok" },
          { label: "建议核对", value: "3", tone: "review" },
          { label: "图片异常", value: "1", tone: "error" },
        ],
        nextActions: [{ id: "start_review", label: "开始核对" }],
      },
    }),
  },
  {
    name: "已取消",
    view: event({
      status: "cancelled",
      stageIndex: 3,
      stageLabel: "AI 拆分为单道题目",
      liveMessage: "已取消导入，没有保存任何内容。",
      progressPct: 60,
    }),
  },
];

export function TaskGallery() {
  return (
    <div className="task-gallery">
      <div className="task-gallery-capsules">
        <TaskCapsule views={[CASES[0].view]} onOpen={() => undefined} />
        <TaskCapsule views={[CASES[1].view]} onOpen={() => undefined} />
        <TaskCapsule views={[CASES[2].view]} onOpen={() => undefined} />
        <TaskCapsule views={[CASES[3].view]} onOpen={() => undefined} />
      </div>
      {CASES.map((item) => (
        <div key={item.name}>
          <h1>{item.name}</h1>
          <TaskProgressPanel
            view={item.view}
            onCancel={() => undefined}
            onBackground={() => undefined}
            onAction={() => undefined}
            onClose={() => undefined}
          />
        </div>
      ))}
    </div>
  );
}
