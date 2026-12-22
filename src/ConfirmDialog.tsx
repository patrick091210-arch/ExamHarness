import { useEffect } from "react";

export type ConfirmDialogProps = {
  open: boolean;
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  busy?: boolean;
  busyLabel?: string;
  onConfirm: () => void;
  onCancel: () => void;
};

export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel = "确认",
  cancelLabel = "取消",
  busy = false,
  busyLabel = "正在处理…",
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  useEffect(() => {
    if (!open || busy) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, busy, onCancel]);

  if (!open) return null;

  return (
    <div className="wizard-backdrop" role="alertdialog" aria-modal="true" aria-labelledby="confirm-dialog-title">
      <div className="wizard">
        <h1 id="confirm-dialog-title">{title}</h1>
        <p>{message}</p>
        {busy && (
          <div className="wizard-progress-box" role="status">
            <div className="inline-bar inline-bar-indeterminate">
              <span />
            </div>
            <p className="caption">{busyLabel}</p>
          </div>
        )}
        <div className="wizard-actions">
          <button className="btn" type="button" disabled={busy} onClick={onCancel}>
            {cancelLabel}
          </button>
          <button className="btn-prominent" type="button" disabled={busy} onClick={onConfirm}>
            {busy ? busyLabel : confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
