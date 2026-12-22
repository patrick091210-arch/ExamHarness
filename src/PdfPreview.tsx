import { useEffect, useRef, useState } from "react";
import * as pdfjs from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

export function PdfPreview({
  dataUrl,
  label,
  loading = false,
  loadingText = "正在读取试卷预览…",
  emptyMessage = "生成预览后，这里会显示排好的试卷页。",
}: {
  dataUrl: string | null;
  label: string;
  loading?: boolean;
  loadingText?: string;
  emptyMessage?: string;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const sheetRef = useRef<HTMLDivElement>(null);
  const docRef = useRef<pdfjs.PDFDocumentProxy | null>(null);
  const taskRef = useRef<pdfjs.PDFDocumentLoadingTask | null>(null);
  const [docReady, setDocReady] = useState(0);
  const [decoding, setDecoding] = useState(false);
  const [rendering, setRendering] = useState(false);
  const [page, setPage] = useState(1);
  const [pageCount, setPageCount] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [width, setWidth] = useState(0);

  // Decode the PDF document once per dataUrl and destroy the loading task when replaced.
  useEffect(() => {
    setPage(1);
    setError(null);
    const prevTask = taskRef.current;
    taskRef.current = null;
    docRef.current = null;
    if (prevTask) void prevTask.destroy();
    if (!dataUrl) {
      setPageCount(0);
      setDecoding(false);
      return;
    }
    let cancelled = false;
    setDecoding(true);
    const loadingTask = pdfjs.getDocument({ data: dataUrlToBytes(dataUrl) });
    taskRef.current = loadingTask;
    (async () => {
      try {
        const doc = await loadingTask.promise;
        if (cancelled) {
          void loadingTask.destroy();
          return;
        }
        docRef.current = doc;
        setPageCount(doc.numPages);
        setDocReady((n) => n + 1);
      } catch (err) {
        if (!cancelled) setError(String(err));
      } finally {
        if (!cancelled) setDecoding(false);
      }
    })();
    return () => {
      cancelled = true;
      if (taskRef.current === loadingTask) {
        taskRef.current = null;
        docRef.current = null;
      }
      void loadingTask.destroy();
    };
  }, [dataUrl]);

  useEffect(() => {
    const node = sheetRef.current;
    if (!node) return;
    let timer = 0;
    const observer = new ResizeObserver((entries) => {
      const next = Math.floor(entries[0]?.contentRect.width ?? 0);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        setWidth((prev) => (Math.abs(prev - next) >= 4 ? next : prev));
      }, 120);
    });
    observer.observe(node);
    setWidth(Math.floor(node.clientWidth));
    return () => {
      window.clearTimeout(timer);
      observer.disconnect();
    };
  }, [dataUrl]);

  useEffect(() => {
    const doc = docRef.current;
    if (!doc || !canvasRef.current || width < 80) {
      return;
    }
    let cancelled = false;
    let renderTask: { cancel: () => void; promise: Promise<void> } | null = null;
    const canvas = canvasRef.current;
    setRendering(true);
    (async () => {
      try {
        const current = Math.min(page, doc.numPages);
        const pdfPage = await doc.getPage(current);
        if (cancelled) return;
        const base = pdfPage.getViewport({ scale: 1, rotation: pdfPage.rotate });
        const scale = Math.max(0.6, (width - 8) / base.width);
        const viewport = pdfPage.getViewport({ scale, rotation: pdfPage.rotate });
        const context = canvas.getContext("2d", { alpha: false });
        if (!context) return;
        const outputScale = window.devicePixelRatio || 1;
        canvas.width = Math.floor(viewport.width * outputScale);
        canvas.height = Math.floor(viewport.height * outputScale);
        canvas.style.width = `${Math.floor(viewport.width)}px`;
        canvas.style.height = `${Math.floor(viewport.height)}px`;
        context.setTransform(1, 0, 0, 1, 0, 0);
        const transform =
          outputScale !== 1 ? [outputScale, 0, 0, outputScale, 0, 0] : undefined;
        renderTask = pdfPage.render({
          canvas: null,
          canvasContext: context,
          viewport,
          transform,
        });
        await renderTask.promise;
        if (!cancelled) setError(null);
      } catch (err) {
        if (!cancelled && !String(err).includes("RenderingCancelled")) {
          setError(String(err));
        }
      } finally {
        if (!cancelled) setRendering(false);
      }
    })();
    return () => {
      cancelled = true;
      renderTask?.cancel();
    };
  }, [docReady, page, width]);

  if (loading && !dataUrl) {
    return (
      <div className="pdf-empty" role="status">
        <div className="inline-bar inline-bar-indeterminate" style={{ maxWidth: 260, marginBottom: 8 }}>
          <span />
        </div>
        <p className="caption">{loadingText}</p>
      </div>
    );
  }

  if (!dataUrl) {
    return (
      <div className="pdf-empty">
        <p>{emptyMessage}</p>
      </div>
    );
  }

  const busyStatus = loading
    ? loadingText
    : decoding
      ? "正在解析 PDF 页面…"
      : rendering
        ? `正在渲染第 ${page} 页…`
        : null;

  return (
    <div className="pdf-preview" aria-label={label}>
      <div className="pdf-toolbar">
        <button className="btn" type="button" disabled={page <= 1 || decoding} onClick={() => setPage((n) => n - 1)}>
          上一页
        </button>
        <span className="caption">
          第 {page} / {pageCount || "—"} 页
        </span>
        <button
          className="btn"
          type="button"
          disabled={!pageCount || page >= pageCount || decoding}
          onClick={() => setPage((n) => n + 1)}
        >
          下一页
        </button>
        {busyStatus && (
          <span className="caption pdf-busy-label" role="status">
            {busyStatus}
          </span>
        )}
      </div>
      {busyStatus && (
        <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 8 }}>
          <span />
        </div>
      )}
      {error && <p className="status-error">{error}</p>}
      <div className="pdf-sheet" ref={sheetRef}>
        <canvas ref={canvasRef} />
      </div>
    </div>
  );
}

function dataUrlToBytes(dataUrl: string): Uint8Array {
  const base64 = dataUrl.split(",")[1] || "";
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}
