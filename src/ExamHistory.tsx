import { useEffect, useState } from "react";
import { examHistory, examPdfDataUrl, exportExam, getExam } from "./api";
import { PdfPreview } from "./PdfPreview";
import type { ExamRecord, HistoryRow } from "./types";

export function ExamHistory({
  inspector,
  search,
  onOpenStudio,
  onNewExam,
}: {
  inspector: boolean;
  search: string;
  onOpenStudio: (exam: ExamRecord) => void;
  onNewExam: () => void;
}) {
  const [rows, setRows] = useState<HistoryRow[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [variant, setVariant] = useState<"student" | "teacher">("student");
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const visible = rows.filter((row) =>
    `${row.title} ${row.compile_status || row.status}`.toLowerCase().includes(search.toLowerCase()),
  );
  const selected = visible.find((row) => row.exam_id === selectedId) ?? visible[0] ?? null;

  async function refresh() {
    const next = await examHistory();
    setRows(next);
    if (!selectedId && next[0]) setSelectedId(next[0].exam_id);
  }

  useEffect(() => {
    refresh().catch((err) => setError(String(err)));
  }, []);

  useEffect(() => {
    if (!selected) {
      setPdfUrl(null);
      return;
    }
    examPdfDataUrl(selected.exam_id, variant)
      .then(setPdfUrl)
      .catch(() => setPdfUrl(null));
  }, [selected, variant]);

  if (!rows.length) {
    return (
      <div className="empty">
        <p>Compiled exams appear here.</p>
        <button className="btn-prominent" onClick={onNewExam}>
          New Exam
        </button>
        {error && <p className="status-error">{error}</p>}
      </div>
    );
  }

  return (
    <div className={`history-layout ${inspector ? "" : "inspector-hidden"}`}>
      <div className="pane">
        {visible.length === 0 && (
          <p className="empty">No exams match this search. Clear the search field to see every compile.</p>
        )}
        <table className="bank-table">
          <thead>
            <tr>
              <th>Title</th>
              <th>Compiled</th>
              <th>Status</th>
            </tr>
          </thead>
          <tbody>
            {visible.map((row) => (
              <tr
                key={row.exam_id}
                aria-selected={selected?.exam_id === row.exam_id}
                className={selected?.exam_id === row.exam_id ? "selected" : ""}
                tabIndex={0}
                onClick={() => setSelectedId(row.exam_id)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    setSelectedId(row.exam_id);
                  }
                }}
              >
                <td>{row.title}</td>
                <td>{formatWhen(row.compiled_at)}</td>
                <td>
                  <span className={row.compile_status === "succeeded" ? "status-ok" : "status-error"}>
                    {row.compile_status === "succeeded"
                      ? "Ready"
                      : row.compile_status === "failed"
                        ? "Failed"
                        : row.status}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <section className="studio-preview" aria-label="History preview">
        <div className="preview-toggle">
          <button className="btn" aria-selected={variant === "student"} onClick={() => setVariant("student")}>
            Student
          </button>
          <button className="btn" aria-selected={variant === "teacher"} onClick={() => setVariant("teacher")}>
            Teacher
          </button>
        </div>
        <PdfPreview dataUrl={pdfUrl} label="History exam preview" />
      </section>
      {inspector && selected && (
        <aside className="pane inspector-pane" aria-label="Compile inspector">
          <div className="inspector-body">
            <h2>Compile</h2>
            <p>{selected.title}</p>
            <p className="muted">{formatWhen(selected.compiled_at)}</p>
            <p className={selected.compile_status === "succeeded" ? "status-ok" : "status-error"}>
              {selected.compile_status === "succeeded" ? "Ready" : selected.compile_status || selected.status}
            </p>
            {selected.engine && <p className="caption">Engine: {selected.engine}</p>}
            <button
              className="btn"
              onClick={() =>
                void exportExam(selected.exam_id)
                  .then(() => refresh())
                  .catch((err) => setError(String(err)))
              }
            >
              Export PDF…
            </button>{" "}
            <button
              className="btn"
              onClick={() =>
                void getExam(selected.exam_id)
                  .then(onOpenStudio)
                  .catch((err) => setError(String(err)))
              }
            >
              Open in Studio
            </button>
            {error && <p className="status-error">{error}</p>}
          </div>
        </aside>
      )}
    </div>
  );
}

function formatWhen(value: string | null): string {
  if (!value) return "Not compiled";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}
