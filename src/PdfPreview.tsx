import { useEffect, useRef, useState } from "react";
import * as pdfjs from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

export function PdfPreview({ dataUrl, label }: { dataUrl: string | null; label: string }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const sheetRef = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState(1);
  const [pageCount, setPageCount] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [width, setWidth] = useState(0);

  useEffect(() => {
    setPage(1);
  }, [dataUrl]);

  useEffect(() => {
    const node = sheetRef.current;
    if (!node) return;
    const observer = new ResizeObserver((entries) => {
      const next = Math.floor(entries[0]?.contentRect.width ?? 0);
      setWidth(next);
    });
    observer.observe(node);
    setWidth(Math.floor(node.clientWidth));
    return () => observer.disconnect();
  }, [dataUrl]);

  useEffect(() => {
    if (!dataUrl || !canvasRef.current || width < 80) {
      if (!dataUrl) setPageCount(0);
      return;
    }
    let cancelled = false;
    let renderTask: { cancel: () => void; promise: Promise<void> } | null = null;
    const canvas = canvasRef.current;
    (async () => {
      try {
        const bytes = dataUrlToBytes(dataUrl);
        const doc = await pdfjs.getDocument({ data: bytes }).promise;
        if (cancelled) return;
        setPageCount(doc.numPages);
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
        if (!cancelled) setError(String(err));
      }
    })();
    return () => {
      cancelled = true;
      renderTask?.cancel();
    };
  }, [dataUrl, page, width]);

  if (!dataUrl) {
    return (
      <div className="pdf-empty">
        <p>Compile a preview to see the typeset exam page.</p>
      </div>
    );
  }

  return (
    <div className="pdf-preview" aria-label={label}>
      <div className="pdf-toolbar">
        <button className="btn" type="button" disabled={page <= 1} onClick={() => setPage((n) => n - 1)}>
          Previous Page
        </button>
        <span className="caption">
          Page {page} of {pageCount || "—"}
        </span>
        <button
          className="btn"
          type="button"
          disabled={!pageCount || page >= pageCount}
          onClick={() => setPage((n) => n + 1)}
        >
          Next Page
        </button>
      </div>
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
