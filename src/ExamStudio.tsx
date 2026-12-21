import { useEffect, useMemo, useState } from "react";
import {
  addExamItem,
  compileExam,
  composeExam,
  examPdfDataUrl,
  exportExam,
  startExport,
  waitForTask,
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

const DEFAULT_REQUEST =
  "AP Calculus BC unit 3, 2 MCQ, 1 FRQ, difficulty 3, 45 minutes, include figures, exclude recent items";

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
  const [units, setUnits] = useState("3");
  const [mcqCount, setMcqCount] = useState(2);
  const [frqCount, setFrqCount] = useState(1);
  const [difficulty, setDifficulty] = useState(3);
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
  const [error, setError] = useState<string | null>(null);
  const [exportNote, setExportNote] = useState<string | null>(null);
  const [bankNote, setBankNote] = useState<string | null>(null);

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
          current = await newExam("Untitled Exam");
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

  useEffect(() => {
    const onCompile = () => {
      void compilePreview();
    };
    window.addEventListener("apforge-compile", onCompile);
    return () => window.removeEventListener("apforge-compile", onCompile);
  });

  useEffect(() => {
    if (compileNonce > 0) void compilePreview();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [compileNonce]);

  useEffect(() => {
    if (exportNonce > 0) void exportFiles();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [exportNonce]);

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
    setBusy("Composing");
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
    setBusy("Compiling");
    setError(null);
    try {
      const report = await qaExam(exam.id);
      setQa(report);
      const outcome = await compileExam(exam.id);
      setCompile(outcome);
      applyExam(outcome.exam);
      if (outcome.student.tectonic_status !== "succeeded") {
        setError(
          outcome.student.log_text?.split("\n").find((line) => line.includes("error")) ||
            "Tectonic could not compile this exam. The log names the first error.",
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
    setBusy("Exporting");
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
    setBusy("Loading bank");
    try {
      const approved = await loadMockBank();
      setBank(await listApproved());
      setBankNote(`Loaded ${approved} approved mock questions.`);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }

  if (!exam) {
    return (
      <div className={`studio-layout ${inspector ? "" : "inspector-hidden"}`}>
        <section className="pane studio-request" aria-label="Exam request">
          <RequestForm
            request={request}
            setRequest={setRequest}
            subjects={subjects}
            subjectCode={subjectCode}
            setSubjectCode={setSubjectCode}
            units={units}
            setUnits={setUnits}
            mcqCount={mcqCount}
            setMcqCount={setMcqCount}
            frqCount={frqCount}
            setFrqCount={setFrqCount}
            difficulty={difficulty}
            setDifficulty={setDifficulty}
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
          <p>Add questions from the bank, then compile a preview.</p>
          <button className="btn" onClick={() => void ensureBank()} disabled={!!busy}>
            Load Mock Bank
          </button>
          {bankNote && <p className="status-ok">{bankNote}</p>}
          {error && <p className="status-error">{error}</p>}
        </div>
        <div className="pdf-empty">
          <p>Compile a preview to see the typeset exam page.</p>
        </div>
      </div>
    );
  }

  return (
    <div className={`studio-layout ${inspector ? "" : "inspector-hidden"}`}>
      <section className="pane studio-request" aria-label="Exam request">
        <RequestForm
          request={request}
          setRequest={setRequest}
          subjects={subjects}
          subjectCode={subjectCode}
          setSubjectCode={setSubjectCode}
          units={units}
          setUnits={setUnits}
          mcqCount={mcqCount}
          setMcqCount={setMcqCount}
          frqCount={frqCount}
          setFrqCount={setFrqCount}
          difficulty={difficulty}
          setDifficulty={setDifficulty}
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
      <section className="pane studio-items" aria-label="Selected questions">
        <div className="studio-item-actions">
          <button className="btn" type="button" onClick={() => void move(-1)} disabled={!selected}>
            Move Up
          </button>
          <button className="btn" type="button" onClick={() => void move(1)} disabled={!selected}>
            Move Down
          </button>
          <button
            className="btn"
            type="button"
            disabled={!selected}
            onClick={() =>
              selected &&
              void replaceExamItem(exam.id, selected.question_id, false).then(applyExam).catch((err) => setError(String(err)))
            }
          >
            Replace Similar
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
            Replace Harder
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
            Remove
          </button>
        </div>
        {exam.items.map((item, index) => (
          <button
            key={item.question_id}
            className={`queue-row ${exam.failing_question_id === item.question_id ? "failing-item" : ""}`}
            aria-selected={selected?.question_id === item.question_id}
            onClick={() => setSelectedId(item.question_id)}
          >
            <strong>
              {index + 1}. {item.question.kind.toUpperCase()}
            </strong>{" "}
            <span className="caption">Unit {item.question.unit || "—"}</span>
            <div>
              <KatexPreview markdown={item.question.stem_md} images={item.question.images} />
            </div>
            {item.reason && <div className="caption">{item.reason}</div>}
            {exam.failing_question_id === item.question_id && (
              <div className="status-error">Compile failed on this item</div>
            )}
          </button>
        ))}
        <div className="studio-add">
          <label className="field">
            Add from Bank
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
              <option value="">Choose an approved question</option>
              {bank.map((question) => (
                <option key={question.id} value={question.id}>
                  {question.kind.toUpperCase()} · {question.stem_md.slice(0, 60)}
                </option>
              ))}
            </select>
          </label>
        </div>
      </section>
      <section className="studio-preview" aria-label="PDF preview">
        <div className="preview-toggle" role="tablist" aria-label="Edition">
          <button
            className="btn"
            role="tab"
            aria-selected={variant === "student"}
            onClick={() => setVariant("student")}
          >
            Student
          </button>
          <button
            className="btn"
            role="tab"
            aria-selected={variant === "teacher"}
            onClick={() => setVariant("teacher")}
          >
            Teacher
          </button>
          <button className="btn" type="button" onClick={() => void compilePreview()} disabled={!!busy}>
            Compile Preview
          </button>
          <button className="btn" type="button" onClick={() => void exportFiles()} disabled={!!busy}>
            Export…
          </button>
        </div>
        {busy && <p className="caption studio-busy">{busy}…</p>}
        {error && <p className="status-error error-banner">{error}</p>}
        {exportNote && <p className="status-ok error-banner">{exportNote}</p>}
        <PdfPreview dataUrl={pdfUrl} label={`${variant} exam preview`} />
      </section>
      {inspector && (
        <aside className="pane inspector-pane" aria-label="Exam inspector">
          <div className="inspector-body">
            <h2>Exam</h2>
            <p>{exam.title}</p>
            <p className="muted">
              {exam.subject_code || "—"} · {exam.template} · {exam.status}
            </p>
            {exam.coverage && (
              <>
                <h3>Coverage</h3>
                <p className="caption">
                  Units {exam.coverage.units.join(", ") || "—"} · {exam.coverage.mcq_count} MCQ ·{" "}
                  {exam.coverage.frq_count} FRQ · {exam.coverage.figure_count} figures
                </p>
                {exam.coverage.notes.map((note) => (
                  <p key={note} className="caption">
                    {note}
                  </p>
                ))}
              </>
            )}
            {qa && (
              <>
                <h3>QA</h3>
                <p className={qa.ok ? "status-ok" : "status-error"}>{qa.ok ? "Passed" : "Needs Fix"}</p>
                {qa.issues.map((issue) => (
                  <p key={issue.message} className="status-error caption">
                    {issue.message}
                  </p>
                ))}
              </>
            )}
            {compile && (
              <>
                <h3>Compile</h3>
                <p
                  className={
                    (variant === "teacher" ? compile.teacher : compile.student).tectonic_status === "succeeded"
                      ? "status-ok"
                      : "status-error"
                  }
                >
                  {(variant === "teacher" ? compile.teacher : compile.student).tectonic_status === "succeeded"
                    ? "Succeeded"
                    : "Failed"}{" "}
                  · {compile.engine} · {variant === "teacher" ? "Teacher" : "Student"}
                </p>
                {compile.repair_attempts > 0 && (
                  <p className="caption">Repair attempts: {compile.repair_attempts}</p>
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
  setUnits: (value: string) => void;
  mcqCount: number;
  setMcqCount: (value: number) => void;
  frqCount: number;
  setFrqCount: (value: number) => void;
  difficulty: number;
  setDifficulty: (value: number) => void;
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
      <h2>Request</h2>
      <label className="field">
        Natural language
        <textarea value={props.request} onChange={(e) => props.setRequest(e.target.value)} />
      </label>
      <label className="field">
        Subject
        <select value={props.subjectCode} onChange={(e) => props.setSubjectCode(e.target.value)}>
          {props.subjects.map((subject) => (
            <option key={subject.id} value={subject.code}>
              {subject.name}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        Units
        <input value={props.units} onChange={(e) => props.setUnits(e.target.value)} />
      </label>
      <label className="field">
        MCQ count
        <input
          type="number"
          min={0}
          value={props.mcqCount}
          onChange={(e) => props.setMcqCount(Number(e.target.value))}
        />
      </label>
      <label className="field">
        FRQ count
        <input
          type="number"
          min={0}
          value={props.frqCount}
          onChange={(e) => props.setFrqCount(Number(e.target.value))}
        />
      </label>
      <label className="field">
        Difficulty
        <input
          type="number"
          min={1}
          max={5}
          value={props.difficulty}
          onChange={(e) => props.setDifficulty(Number(e.target.value))}
        />
      </label>
      <label className="field">
        Time (minutes)
        <input
          type="number"
          min={1}
          value={props.minutes}
          onChange={(e) => props.setMinutes(Number(e.target.value))}
        />
      </label>
      <label className="field checkbox-row">
        <input type="checkbox" checked={props.figures} onChange={(e) => props.setFigures(e.target.checked)} />
        Must include figures
      </label>
      <label className="field checkbox-row">
        <input
          type="checkbox"
          checked={props.excludeRecent}
          onChange={(e) => props.setExcludeRecent(e.target.checked)}
        />
        Exclude recent items
      </label>
      <button className="btn-prominent" type="submit" disabled={!!props.busy}>
        Compose Exam
      </button>{" "}
      <button className="btn" type="button" onClick={props.onMockBank} disabled={!!props.busy}>
        Load Mock Bank
      </button>
      {props.busy === "Loading bank" && <p className="caption">Loading mock questions…</p>}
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
