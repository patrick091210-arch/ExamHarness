import { useEffect, useState } from "react";
import {
  examHistory,
  examPdfDataUrl,
  getExam,
  getSettings,
  pickExportDirectory,
  saveSettings,
  startExport,
  waitForTask,
} from "./api";
import { engineLabel, statusLabel } from "./copy/zh-Hans";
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
  const [loading, setLoading] = useState(true);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [variant, setVariant] = useState<"student" | "teacher">("student");
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [loadingPdf, setLoadingPdf] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const visible = rows.filter((row) =>
    `${row.title} ${historyStatus(row)}`.toLowerCase().includes(search.toLowerCase()),
  );
  const selected = visible.find((row) => row.exam_id === selectedId) ?? visible[0] ?? null;

  async function refresh() {
    setLoading(true);
    try {
      const next = await examHistory();
      setRows(next);
      setSelectedId((cur) => (cur && next.some((r) => r.exam_id === cur) ? cur : next[0]?.exam_id ?? null));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    refresh().catch((err) => setError(String(err)));
  }, []);

  useEffect(() => {
    if (!selected) {
      setPdfUrl(null);
      setLoadingPdf(false);
      return;
    }
    let active = true;
    setLoadingPdf(true);
    examPdfDataUrl(selected.exam_id, variant)
      .then((next) => {
        if (active) setPdfUrl(next);
      })
      .catch(() => {
        if (active) setPdfUrl(null);
      })
      .finally(() => {
        if (active) setLoadingPdf(false);
      });
    return () => {
      active = false;
    };
  }, [selected?.exam_id, variant]);

  async function exportSelected(chooseFolder = false) {
    if (!selected) return;
    setExporting(true);
    setError(null);
    setNote(null);
    try {
      const settings = await getSettings();
      let dest = !chooseFolder ? settings.default_export_dir : null;
      if (!dest) {
        dest = await pickExportDirectory();
        if (!dest) {
          setExporting(false);
          return;
        }
        if (!settings.default_export_dir) {
          await saveSettings({ ...settings, default_export_dir: dest }).catch(() => undefined);
        }
      }
      const handle = await startExport(selected.exam_id, dest);
      window.dispatchEvent(new CustomEvent("apforge-task-open"));
      await waitForTask(handle.taskId);
      setNote(`已导出到 ${dest}`);
      await refresh();
    } catch (err) {
      const text = String(err).replace(/^Error:\s*/, "");
      if (!text.includes("已取消")) setError(text);
    } finally {
      setExporting(false);
    }
  }

  if (loading && rows.length === 0) {
    return (
      <div className="skeleton-list" role="status" aria-label="正在加载历史试卷">
        <div className="inline-bar inline-bar-indeterminate" style={{ maxWidth: 260, marginBottom: 12 }}>
          <span />
        </div>
        <div className="skeleton-row" />
        <div className="skeleton-row" />
        <div className="skeleton-row" />
      </div>
    );
  }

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
        {visible.length === 0 && <p className="empty">没有符合搜索的试卷。</p>}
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
                onClick={() => {
                  setSelectedId(row.exam_id);
                  setNote(null);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    setSelectedId(row.exam_id);
                    setNote(null);
                  }
                }}
              >
                <td>{row.title}</td>
                <td>{formatWhen(row.compiled_at)}</td>
                <td>
                  <span className={row.compile_status === "succeeded" ? "status-ok" : "status-error"}>
                    {historyStatus(row)}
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
        <PdfPreview
          dataUrl={pdfUrl}
          loading={loadingPdf}
          loadingText={variant === "teacher" ? "正在读取解析卷 PDF…" : "正在读取学生卷 PDF…"}
          emptyMessage="这份试卷还没有生成 PDF 预览，点击“在组卷中打开”即可重新排版。"
          label="试卷预览"
        />
      </section>
      {inspector && selected && (
        <aside className="pane inspector-pane" aria-label="排版详情">
          <div className="inspector-body">
            <h2>排版详情</h2>
            <p>{selected.title}</p>
            <p className="muted">{formatWhen(selected.compiled_at)}</p>
            <p className={selected.compile_status === "succeeded" ? "status-ok" : "status-error"}>
              {historyStatus(selected)}
            </p>
            {selected.engine && <p className="caption">引擎：{engineLabel(selected.engine)}</p>}
            {exporting && (
              <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 8 }}>
                <span />
              </div>
            )}
            <div className="segmented-row">
              <button
                className="btn-prominent"
                type="button"
                disabled={exporting}
                onClick={() => void exportSelected(false)}
              >
                {exporting ? "正在导出…" : "导出 PDF"}
              </button>
              <button
                className="btn"
                type="button"
                disabled={exporting}
                onClick={() => void exportSelected(true)}
              >
                另存到…
              </button>
              <button
                className="btn"
                type="button"
                onClick={() =>
                  void getExam(selected.exam_id)
                    .then(onOpenStudio)
                    .catch((err) => setError(String(err)))
                }
              >
                在组卷中打开
              </button>
            </div>
            {note && <p className="status-ok caption">{note}</p>}
            {error && <p className="status-error caption">{error}</p>}
          </div>
        </aside>
      )}
    </div>
  );
}

function historyStatus(row: HistoryRow): string {
  if (row.compile_status === "succeeded") return "可导出";
  if (row.compile_status === "failed") return "排版未完成";
  return statusLabel(row.status);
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
