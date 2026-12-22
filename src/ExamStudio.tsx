import { useEffect, useMemo, useRef, useState } from "react";
import {
  addExamItem,
  compileExam,
  compileOutcome,
  startCompile,
  waitForTask,
  composeExam,
  examPdfDataUrl,
  exportExam,
  startExport,
  getExam,
  listApproved,
  loadMockBank,
  newExam,
  qaExam,
  removeExamItem,
  reorderExamItems,
  replaceExamItem,
} from "./api";
import { KatexPreview } from "./KatexPreview";
import { PdfPreview } from "./PdfPreview";
import type { CompileOutcome, ExamRecord, QaReport, QuestionRecord, Subject } from "./types";
import { engineLabel, inspectorNote, statusLabel, subjectLabel } from "./copy/zh-Hans";
import { RepairChangeSheet, type RepairChange } from "./RepairChangeSheet";

function templateLabel(template: string): string {
  if (template === "ap_mcq") return "选择题卷";
  if (template === "ap_frq") return "简答题卷";
  if (template === "mixed") return "混合卷";
  return template;
}

const DEFAULT_REQUEST =
  "微积分 BC 第 3 单元，2 道选择题、1 道简答题，45 分钟，中等难度，要有图";

const PRESETS = [
  { name: "单元小测 15 分钟", text: "微积分 BC 第 3 单元，3 道选择题，15 分钟，中等难度", mcq: 3, frq: 0, minutes: 15, units: "3" },
  { name: "期中模拟 45 分钟", text: "微积分 BC 第 2、3 单元，4 道选择题、2 道简答题，45 分钟，中等难度，要有图", mcq: 4, frq: 2, minutes: 45, units: "2,3" },
  { name: "全真模拟", text: "微积分 BC，5 道选择题、2 道简答题，90 分钟，中等难度", mcq: 5, frq: 2, minutes: 90, units: "" },
  { name: "错题巩固", text: "微积分 BC 第 3 单元，2 道选择题、1 道简答题，30 分钟，偏难", mcq: 2, frq: 1, minutes: 30, units: "3" },
];

function parseSentence(text: string): { mcq?: number; frq?: number; minutes?: number; units?: string; difficulty?: number } {
  const mcq = text.match(/(\d+)\s*道?选择题/);
  const frq = text.match(/(\d+)\s*道?简答/);
  const minutes = text.match(/(\d+)\s*分钟/);
  const units = text.match(/第\s*([0-9、,，\s]+)\s*单元/);
  const difficulty = text.includes("偏难") || text.includes("较难") ? 4 : text.includes("容易") ? 2 : text.includes("中等") ? 3 : undefined;
  return {
    mcq: mcq ? Number(mcq[1]) : undefined,
    frq: frq ? Number(frq[1]) : undefined,
    minutes: minutes ? Number(minutes[1]) : undefined,
    units: units ? units[1].replace(/[、，\s]+/g, ",") : undefined,
    difficulty,
  };
}

export function ExamStudio({
  inspector,
  subjects,
  examId,
  onExamChange,
  pendingQuestionId,
  onPendingConsumed,
  compileNonce,
  exportNonce,
}: {
  inspector: boolean;
  subjects: Subject[];
  examId: number | null;
  onExamChange: (exam: ExamRecord | null) => void;
  pendingQuestionId: number | null;
  onPendingConsumed: () => void;
  compileNonce: number;
  exportNonce: number;
}) {
  const [request, setRequest] = useState(DEFAULT_REQUEST);
  const [subjectCode, setSubjectCode] = useState("CALC_BC");
  const [units, set单元] = useState("3");
  const [mcqCount, setMcqCount] = useState(2);
  const [frqCount, setFrqCount] = useState(1);
  const [difficulty, set难度] = useState(3);
  const [minutes, setMinutes] = useState(45);
  const [figures, setFigures] = useState(true);
  const [excludeRecent, setExcludeRecent] = useState(true);
  const [exam, setExam] = useState<ExamRecord | null>(null);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [variant, setVariant] = useState<"student" | "teacher">("student");
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [qa, setQa] = useState<QaReport | null>(null);
  const [compile, setCompile] = useState<CompileOutcome | null>(null);
  const [bank, setBank] = useState<QuestionRecord[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [replaceUndo, setReplaceUndo] = useState<{
    examId: number;
    previousId: number;
    replacementId: number | null;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [exportNote, setExportNote] = useState<string | null>(null);
  const [bankNote, setBankNote] = useState<string | null>(null);
  const [repairChange, setRepairChange] = useState<RepairChange | null>(null);

  const selected = useMemo(
    () => exam?.items.find((item) => item.question_id === selectedId) ?? exam?.items[0] ?? null,
    [exam, selectedId],
  );

  useEffect(() => {
    if (!examId) return;
    getExam(examId)
      .then((next) => {
        setExam(next);
        onExamChange(next);
        setSelectedId(next.items[0]?.question_id ?? null);
      })
      .catch((err) => setError(String(err)));
  }, [examId]);

  useEffect(() => {
    if (!pendingQuestionId) return;
    void (async () => {
      try {
        let current = exam;
        if (!current) {
          current = await newExam("未命名试卷");
        }
        const next = await addExamItem(current.id, pendingQuestionId);
        applyExam(next);
      } catch (err) {
        setError(String(err));
      } finally {
        onPendingConsumed();
      }
    })();
  }, [pendingQuestionId]);

  const compilePreviewRef = useRef<() => void>(() => {});
  compilePreviewRef.current = () => {
    void compilePreview();
  };
  useEffect(() => {
    const onCompile = () => compilePreviewRef.current();
    window.addEventListener("apforge-compile", onCompile);
    return () => window.removeEventListener("apforge-compile", onCompile);
  }, []);

  useEffect(() => {
    if (compileNonce > 0) void compilePreview();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [compileNonce]);

  useEffect(() => {
    if (exportNonce > 0) void exportFiles();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [exportNonce]);

  useEffect(() => {
    if (!exam || exam.items.length === 0) return;
    const handle = window.setTimeout(() => {
      void compileExam(exam.id)
        .then((outcome) => {
          setCompile(outcome);
          applyExam(outcome.exam);
        })
        .catch((err) => setError(String(err)));
    }, 1500);
    return () => window.clearTimeout(handle);
    // D11: recompile 1.5s after the exam contents change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [exam?.id, exam?.items.map((item) => item.question_id).join(",")]);

  useEffect(() => {
    if (!exam) {
      setPdfUrl(null);
      return;
    }
    examPdfDataUrl(exam.id, variant)
      .then(setPdfUrl)
      .catch(() => setPdfUrl(null));
  }, [exam, variant, compile]);

  function applyExam(next: ExamRecord) {
    setExam(next);
    onExamChange(next);
    setSelectedId((current) =>
      current && next.items.some((item) => item.question_id === current)
        ? current
        : next.items[0]?.question_id ?? null,
    );
  }

  async function compose() {
    setBusy("正在组卷");
    setError(null);
    setExportNote(null);
    try {
      const next = await composeExam({
        request_text: request,
        blueprint: {
          title: "",
          subject_code: subjectCode,
          units: units
            .split(",")
            .map((u) => u.trim())
            .filter(Boolean),
          mcq_count: mcqCount,
          frq_count: frqCount,
          difficulty,
          time_limit_minutes: minutes,
          must_include_figures: figures,
          exclude_recent: excludeRecent,
          recent_year_cutoff: 2024,
          request_text: request,
        },
      });
      applyExam(next);
      setCompile(null);
      setQa(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }

  async function compilePreview() {
    if (!exam) return;
      setBusy("正在生成预览");
    setError(null);
    try {
      const report = await qaExam(exam.id);
      setQa(report);
      const handle = await startCompile(exam.id);
      window.dispatchEvent(new CustomEvent("apforge-task-open"));
      await waitForTask(handle.taskId);
      const outcome = await compileOutcome(exam.id);
      setCompile(outcome);
      applyExam(outcome.exam);
      if (outcome.student.tectonic_status !== "succeeded") {
        setError(
          outcome.student.log_text?.split("\n").find((line) => line.includes("error")) ||
            "试卷排版没有成功。出错的题目已标出。",
        );
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }

  async function exportFiles() {
    if (!exam) return;
    setBusy("正在导出");
    setError(null);
    try {
      const { open, save } = await import("@tauri-apps/plugin-dialog");
      void open;
      const chosen = await save({
        defaultPath: "APForge 试卷",
        title: "选择导出位置",
      });
      if (!chosen) {
        setBusy(null);
        return;
      }
      const dest = chosen.replace(/\/[^/]+$/, "");
      const handle = await startExport(exam.id, dest || chosen);
      await waitForTask(handle.taskId);
      const outcome = await exportExam(exam.id);
      applyExam(outcome.exam);
      setExportNote(`已导出到 ${dest || chosen}`);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }

  async function move(delta: number) {
    if (!exam || !selected) return;
    const ids = exam.items.map((item) => item.question_id);
    const index = ids.indexOf(selected.question_id);
    const next = index + delta;
    if (next < 0 || next >= ids.length) return;
    [ids[index], ids[next]] = [ids[next], ids[index]];
    applyExam(await reorderExamItems(exam.id, ids));
  }

  async function ensureBank() {
    setBusy("正在载入示例题");
    try {
      const approved = await loadMockBank();
      setBank(await listApproved());
      setBankNote(`已载入 ${approved} 道示例题。`);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }

  if (!exam) {
    return (
      <div className={`studio-layout ${inspector ? "" : "inspector-hidden"}`}>
        <section className="pane studio-request" aria-label="组卷要求">
          <RequestForm
            request={request}
            setRequest={setRequest}
            subjects={subjects}
            subjectCode={subjectCode}
            setSubjectCode={setSubjectCode}
            units={units}
            set单元={set单元}
            mcqCount={mcqCount}
            setMcqCount={setMcqCount}
            frqCount={frqCount}
            setFrqCount={setFrqCount}
            difficulty={difficulty}
            set难度={set难度}
            minutes={minutes}
            setMinutes={setMinutes}
            figures={figures}
            setFigures={setFigures}
            excludeRecent={excludeRecent}
            setExcludeRecent={setExcludeRecent}
            busy={busy}
            onCompose={() => void compose()}
            onMockBank={() => void ensureBank()}
            bankNote={bankNote}
          />
        </section>
        <div className="empty">
          <p>从题库添加题目，然后生成预览。</p>
          <button className="btn" onClick={() => void ensureBank()} disabled={!!busy}>
            载入示例题库
          </button>
          {bankNote && <p className="status-ok">{bankNote}</p>}
          {error && <p className="status-error">{error}</p>}
        </div>
        <div className="pdf-empty">
          <p>点“生成预览”查看排好版的试卷。</p>
        </div>
      </div>
    );
  }

  return (
    <div className={`studio-layout ${inspector ? "" : "inspector-hidden"}`}>
      <section className="pane studio-request" aria-label="组卷要求">
        <RequestForm
          request={request}
          setRequest={setRequest}
          subjects={subjects}
          subjectCode={subjectCode}
          setSubjectCode={setSubjectCode}
          units={units}
          set单元={set单元}
          mcqCount={mcqCount}
          setMcqCount={setMcqCount}
          frqCount={frqCount}
          setFrqCount={setFrqCount}
          difficulty={difficulty}
          set难度={set难度}
          minutes={minutes}
          setMinutes={setMinutes}
          figures={figures}
          setFigures={setFigures}
          excludeRecent={excludeRecent}
          setExcludeRecent={setExcludeRecent}
          busy={busy}
          onCompose={() => void compose()}
          onMockBank={() => void ensureBank()}
          bankNote={bankNote}
        />
      </section>
      <section className="pane studio-items" aria-label="已选题目">
        <div className="studio-item-actions">
          <button className="btn" type="button" onClick={() => void move(-1)} disabled={!selected}>
            上移
          </button>
          <button className="btn" type="button" onClick={() => void move(1)} disabled={!selected}>
            下移
          </button>
          <button
            className="btn"
            type="button"
            disabled={!selected}
            onClick={() =>
              selected &&
              void replaceExamItem(exam.id, selected.question_id, false)
                .then((next) => {
                  const replacement = next.items.find(
                    (item) => !exam.items.some((old) => old.question_id === item.question_id),
                  );
                  setReplaceUndo({
                    examId: exam.id,
                    previousId: selected.question_id,
                    replacementId: replacement?.question_id ?? null,
                  });
                  applyExam(next);
                })
                .catch((err) => setError(String(err)))
            }
          >
            换一道类似题
          </button>
          <button
            className="btn"
            type="button"
            disabled={!selected}
            onClick={() =>
              selected &&
              void replaceExamItem(exam.id, selected.question_id, true).then(applyExam).catch((err) => setError(String(err)))
            }
          >
            换一道更难的
          </button>
          <button
            className="btn"
            type="button"
            disabled={!selected}
            onClick={() =>
              selected &&
              void removeExamItem(exam.id, selected.question_id).then(applyExam).catch((err) => setError(String(err)))
            }
          >
            移出试卷
          </button>
        </div>
        {replaceUndo && exam && (
          <p className="caption studio-busy">
            已换成一道类似题
            <button
              className="btn"
              type="button"
                onClick={() => {
                void addExamItem(replaceUndo.examId, replaceUndo.previousId)
                  .then((next) =>
                    replaceUndo.replacementId
                      ? removeExamItem(replaceUndo.examId, replaceUndo.replacementId)
                      : next,
                  )
                  .then(applyExam)
                  .catch((err) => setError(String(err)));
                setReplaceUndo(null);
              }}
            >
              撤销
            </button>
          </p>
        )}
        {exam.items.map((item, index) => (
          <button
            key={item.question_id}
            draggable
            className={`queue-row ${exam.failing_question_id === item.question_id ? "failing-item" : ""}`}
            aria-selected={selected?.question_id === item.question_id}
            onClick={() => setSelectedId(item.question_id)}
            onDragStart={(event) => event.dataTransfer.setData("text/plain", String(item.question_id))}
            onDragOver={(event) => event.preventDefault()}
            onDrop={(event) => {
              event.preventDefault();
              const from = Number(event.dataTransfer.getData("text/plain"));
              if (!from || from === item.question_id) return;
              const ids = exam.items.map((row) => row.question_id).filter((id) => id !== from);
              const at = ids.indexOf(item.question_id);
              ids.splice(at, 0, from);
              void reorderExamItems(exam.id, ids).then(applyExam).catch((err) => setError(String(err)));
            }}
          >
            <strong>
              {index + 1}. {item.question.kind === "frq" ? "简答题" : "选择题"}
            </strong>{" "}
            <span className="caption">第 {item.question.unit || "—"} 单元</span>
            <div>
              <KatexPreview markdown={item.question.stem_md} images={item.question.images} />
            </div>
            {item.reason && <div className="caption">{inspectorNote(item.reason)}</div>}
            {exam.failing_question_id === item.question_id && (
              <div className="status-error">这道题排版出错</div>
            )}
          </button>
        ))}
        <div className="studio-add">
          <label className="field">
            从题库添加…
            <select
              defaultValue=""
              onChange={(e) => {
                const id = Number(e.target.value);
                if (!id) return;
                void addExamItem(exam.id, id).then(applyExam).catch((err) => setError(String(err)));
                e.target.value = "";
              }}
              onFocus={() => {
                if (!bank.length) void listApproved().then(setBank);
              }}
            >
              <option value="">选择一道已入库的题</option>
              {bank.map((question) => (
                <option key={question.id} value={question.id}>
                  {question.kind.toUpperCase()} · {question.stem_md.slice(0, 60)}
                </option>
              ))}
            </select>
          </label>
        </div>
      </section>
      <section className="studio-preview" aria-label="试卷预览">
        <div className="preview-toggle" role="tablist" aria-label="试卷版本">
          <button
            className="btn"
            role="tab"
            aria-selected={variant === "student"}
            onClick={() => setVariant("student")}
          >
            学生卷
          </button>
          <button
            className="btn"
            role="tab"
            aria-selected={variant === "teacher"}
            onClick={() => setVariant("teacher")}
          >
            解析卷
          </button>
          <button className="btn" type="button" onClick={() => void compilePreview()} disabled={!!busy}>
            生成预览
          </button>
          <button className="btn" type="button" onClick={() => void exportFiles()} disabled={!!busy}>
            导出学生卷
          </button>
          <button className="btn" type="button" onClick={() => { setVariant("teacher"); void exportFiles(); }} disabled={!!busy}>
            导出解析卷
          </button>
        </div>
        {busy && <p className="caption studio-busy">{busy}…</p>}
        {error && <p className="status-error error-banner">{error}</p>}
        {exportNote && <p className="status-ok error-banner">{exportNote}</p>}
        <PdfPreview dataUrl={pdfUrl} label={variant === "teacher" ? "解析卷预览" : "学生卷预览"} />
      </section>
      {inspector && (
        <aside className="pane inspector-pane" aria-label="试卷详情">
          <div className="inspector-body">
            <h2>试卷信息</h2>
            <p>{exam.title}</p>
            <p className="muted">
              {subjectLabel(exam.subject_code || "", exam.subject_code || "—")} · {templateLabel(exam.template)} · {statusLabel(exam.status)}
            </p>
            {exam.coverage && (
              <>
                <h3>考点覆盖</h3>
                <p className="caption">
                  单元 {exam.coverage.units.join(", ") || "—"} · {exam.coverage.mcq_count} 道选择题 ·{" "}
                  {exam.coverage.frq_count} 道简答题 · {exam.coverage.figure_count} 张图
                </p>
                {exam.coverage.notes.map((note) => (
                  <p key={note} className="caption">
                    {inspectorNote(note)}
                  </p>
                ))}
              </>
            )}
            {qa && (
              <>
                <h3>排版前检查</h3>
                <p className={qa.ok ? "status-ok" : "status-error"}>{qa.ok ? "通过" : "需要处理"}</p>
                {qa.issues.map((issue) => (
                  <p key={issue.message} className="status-error caption">
                    {issue.message}
                  </p>
                ))}
              </>
            )}
            {compile && (
              <>
                <h3>排版</h3>
                <p
                  className={
                    (variant === "teacher" ? compile.teacher : compile.student).tectonic_status === "succeeded"
                      ? "status-ok"
                      : "status-error"
                  }
                >
                  {(variant === "teacher" ? compile.teacher : compile.student).tectonic_status === "succeeded"
                    ? "排版完成"
                    : "排版未完成"}{" "}
                  · {engineLabel(compile.engine)} · {variant === "teacher" ? "解析卷" : "学生卷"}
                </p>
                {compile.repair_attempts > 0 && (
                  <p className="caption">
                    {compile.repaired_notes?.[0]?.question_number
                      ? `自动修复了第 ${compile.repaired_notes[0].question_number} 题`
                      : `已自动修复 ${compile.repair_attempts} 处排版问题`}
                    {compile.repaired_notes?.[0] && (
                      <button
                        className="btn"
                        type="button"
                        onClick={() => {
                          const note = compile.repaired_notes?.[0];
                          if (!note) return;
                          setRepairChange({
                            questionNumber: note.question_number,
                            before: note.before,
                            after: note.after,
                          });
                        }}
                      >
                        查看改动
                      </button>
                    )}
                  </p>
                )}
                {(variant === "teacher" ? compile.teacher : compile.student).tectonic_status !== "succeeded" &&
                  (variant === "teacher" ? compile.teacher.log_text : compile.student.log_text) && (
                    <pre className="compile-log">
                      {firstError(
                        (variant === "teacher" ? compile.teacher.log_text : compile.student.log_text) || "",
                      )}
                    </pre>
                  )}
              </>
            )}
          </div>
        </aside>
      )}
      {repairChange && <RepairChangeSheet change={repairChange} onClose={() => setRepairChange(null)} />}
    </div>
  );
}

function RequestForm(props: {
  request: string;
  setRequest: (value: string) => void;
  subjects: Subject[];
  subjectCode: string;
  setSubjectCode: (value: string) => void;
  units: string;
  set单元: (value: string) => void;
  mcqCount: number;
  setMcqCount: (value: number) => void;
  frqCount: number;
  setFrqCount: (value: number) => void;
  difficulty: number;
  set难度: (value: number) => void;
  minutes: number;
  setMinutes: (value: number) => void;
  figures: boolean;
  setFigures: (value: boolean) => void;
  excludeRecent: boolean;
  setExcludeRecent: (value: boolean) => void;
  busy: string | null;
  onCompose: () => void;
  onMockBank: () => void;
  bankNote?: string | null;
}) {
  return (
    <form
      className="inspector-body"
      onSubmit={(e) => {
        e.preventDefault();
        props.onCompose();
      }}
    >
      <h2>组卷要求</h2>
      <p className="caption">选一个场景开始</p>
      <div className="chip-row">
        {PRESETS.map((preset) => (
          <button
            key={preset.name}
            className="btn"
            type="button"
            onClick={() => {
              props.setRequest(preset.text);
              props.setMcqCount(preset.mcq);
              props.setFrqCount(preset.frq);
              props.setMinutes(preset.minutes);
              props.set单元(preset.units);
            }}
          >
            {preset.name}
          </button>
        ))}
      </div>
      <label className="field">
        用一句话描述你想要的试卷
        <textarea
          value={props.request}
          onChange={(e) => {
            const text = e.target.value;
            props.setRequest(text);
            const parsed = parseSentence(text);
            if (parsed.mcq !== undefined) props.setMcqCount(parsed.mcq);
            if (parsed.frq !== undefined) props.setFrqCount(parsed.frq);
            if (parsed.minutes !== undefined) props.setMinutes(parsed.minutes);
            if (parsed.units !== undefined) props.set单元(parsed.units);
            if (parsed.difficulty !== undefined) props.set难度(parsed.difficulty);
          }}
        />
      </label>
      <p className="caption">
        我理解为：选择题 {props.mcqCount} · 简答题 {props.frqCount} · {props.minutes} 分钟
        {props.units ? ` · 第 ${props.units} 单元` : ""}
      </p>
      <label className="field">
        科目
        <select value={props.subjectCode} onChange={(e) => props.setSubjectCode(e.target.value)}>
          {props.subjects.map((subject) => (
            <option key={subject.id} value={subject.code}>
              {subjectLabel(subject.code, subject.name)}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        单元
        <input value={props.units} onChange={(e) => props.set单元(e.target.value)} />
      </label>
      <label className="field">
        选择题
        <input
          type="number"
          min={0}
          value={props.mcqCount}
          onChange={(e) => props.setMcqCount(Number(e.target.value))}
        />
      </label>
      <label className="field">
        简答题
        <input
          type="number"
          min={0}
          value={props.frqCount}
          onChange={(e) => props.setFrqCount(Number(e.target.value))}
        />
      </label>
      <label className="field">
        难度
        <input
          type="number"
          min={1}
          max={5}
          value={props.difficulty}
          onChange={(e) => props.set难度(Number(e.target.value))}
        />
      </label>
      <label className="field">
        考试时长
        <input
          type="number"
          min={1}
          value={props.minutes}
          onChange={(e) => props.setMinutes(Number(e.target.value))}
        />
      </label>
      <label className="field checkbox-row">
        <input type="checkbox" checked={props.figures} onChange={(e) => props.setFigures(e.target.checked)} />
        包含带图的题
      </label>
      <label className="field checkbox-row">
        <input
          type="checkbox"
          checked={props.excludeRecent}
          onChange={(e) => props.setExcludeRecent(e.target.checked)}
        />
        不用最近两年的真题
      </label>
      <button className="btn-prominent" type="submit" disabled={!!props.busy}>
        生成试卷
      </button>{" "}
      <button className="btn" type="button" onClick={props.onMockBank} disabled={!!props.busy}>
        载入示例题库
      </button>
      {props.busy === "Loading bank" && <p className="caption">正在载入示例题…</p>}
      {props.bankNote && <p className="status-ok caption">{props.bankNote}</p>}
    </form>
  );
}

function firstError(log: string): string {
  return (
    log
      .split("\n")
      .find((line) => /error|!/.test(line.toLowerCase())) || log.slice(0, 280)
  );
}
