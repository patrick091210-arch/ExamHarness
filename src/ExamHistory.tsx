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
        <p>生成过的试卷会出现在这里。</p>
        <button className="btn-prominent" onClick={onNewExam}>
          新建试卷
        </button>
        {error && <p className="status-error">{error}</p>}
      </div>
    );
  }

  return (
    <div className={`history-layout ${inspector ? "" : "inspector-hidden"}`}>
      <div className="pane">
        {visible.length === 0 && (
          <p className="empty">没有符合搜索的试卷。</p>
        )}
        <table className="bank-table">
          <thead>
            <tr>
              <th>标题</th>
              <th>生成时间</th>
              <th>状态</th>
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
                      ? "可导出"
                      : row.compile_status === "failed"
                        ? "排版未完成"
                        : row.status}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <section className="studio-preview" aria-label="试卷预览">
        <div className="preview-toggle">
          <button className="btn" aria-selected={variant === "student"} onClick={() => setVariant("student")}>
            学生卷
          </button>
          <button className="btn" aria-selected={variant === "teacher"} onClick={() => setVariant("teacher")}>
            解析卷
          </button>
        </div>
        <PdfPreview dataUrl={pdfUrl} label="试卷预览" />
      </section>
      {inspector && selected && (
        <aside className="pane inspector-pane" aria-label="排版详情">
          <div className="inspector-body">
            <h2>排版</h2>
            <p>{selected.title}</p>
            <p className="muted">{formatWhen(selected.compiled_at)}</p>
            <p className={selected.compile_status === "succeeded" ? "status-ok" : "status-error"}>
              {selected.compile_status === "succeeded" ? "可导出" : selected.compile_status || selected.status}
            </p>
            {selected.engine && <p className="caption"></p>}
            <button
              className="btn"
              onClick={() =>
                void exportExam(selected.exam_id)
                  .then(() => refresh())
                  .catch((err) => setError(String(err)))
              }
            >
              导出…
            </button>{" "}
            <button
              className="btn"
              onClick={() =>
                void getExam(selected.exam_id)
                  .then(onOpenStudio)
                  .catch((err) => setError(String(err)))
              }
            >
              在组卷中打开
            </button>
            {error && <p className="status-error">{error}</p>}
          </div>
        </aside>
      )}
    </div>
  );
}

function formatWhen(value: string | null): string {
  if (!value) return "尚未生成";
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
