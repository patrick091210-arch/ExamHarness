import { useEffect, useState } from "react";
import {
  approveCleanQuestions,
  approveQuestion,
  deleteImport,
  deleteQuestion,
  importSourceDataUrl,
  previewDeleteImport,
  previewDeleteQuestion,
  saveQuestion,
} from "./api";
import { ConfirmDialog } from "./ConfirmDialog";
import { copy, friendlyImportError, glossary, kindLabel, statusLabel, subjectLabel } from "./copy/zh-Hans";
import { KatexPreview } from "./KatexPreview";
import { PdfPreview } from "./PdfPreview";
import type { ImportQueue, QuestionEdit, ReviewItem, Subject } from "./types";

export type Grade = "ok" | "review" | "bad";

function isMissingPlaceholder(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed) return true;
  const lower = trimmed.toLowerCase();
  return (
    lower.includes("[missing") ||
    lower.includes("missing in source") ||
    lower.includes("[choice text missing") ||
    lower.includes("[omitted")
  );
}

function hasMissingText(item: ReviewItem): boolean {
  if (isMissingPlaceholder(item.question.stem_md)) return true;
  if (item.question.kind === "mcq") {
    if (item.question.choices.length < 2) return true;
    if (item.question.choices.some((c) => isMissingPlaceholder(c.text_md))) return true;
  }
  return false;
}

export function gradeOf(item: ReviewItem): Grade {
  if (item.question.images.some((image) => image.missing) || item.question.flags.some((flag) => flag.includes("Missing image"))) {
    return "bad";
  }
  if (
    item.question.flags.length > 0 ||
    item.question.images.some((image) => image.low_resolution) ||
    !item.question.answer_key ||
    hasMissingText(item)
  ) {
    return "review";
  }
  return "ok";
}

function gradeMark(grade: Grade): string {
  if (grade === "ok") return "● 正常";
  if (grade === "review") return "▲ 建议核对";
  return "✕ 图片异常";
}

function flagText(flag: string): string {
  if (flag.includes("Missing image")) return "图片缺失";
  if (flag.includes("Low-resolution")) return "图片偏模糊";
  if (flag.includes("Missing answer")) return "缺答案";
  if (flag.includes("Missing unit")) return "缺单元";
  if (flag.includes("Missing stem content")) return "题干内容缺失（请对照原页补全）";
  if (flag.includes("Missing choices")) return "缺少选项（请对照原页补全）";
  const choiceMatch = flag.match(/^Missing choice\s+([A-Z])$/i);
  if (choiceMatch) return `选项 ${choiceMatch[1].toUpperCase()} 内容缺失（请对照原页补全）`;
  return flag;
}

type PendingDelete = {
  kind: "import" | "question";
  id: number;
  force: boolean;
  title: string;
  message: string;
};

export function ImportReview({
  queue,
  search,
  selected,
  selectedId,
  onSelect,
  inspector,
  subjects,
  onSaved,
  onImport,
  dragging,
}: {
  queue: ImportQueue[];
  search: string;
  selected: ReviewItem | null;
  selectedId: number | null;
  onSelect: (id: number) => void;
  inspector: boolean;
  subjects: Subject[];
  onSaved: () => Promise<void>;
  onImport: () => void;
  dragging: boolean;
}) {
  const [filter, setFilter] = useState<"all" | "review" | "bad">("all");
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [batchApproving, setBatchApproving] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<PendingDelete | null>(null);
  const [deleting, setDeleting] = useState(false);

  const items = queue.flatMap((group) => group.items);
  const counts = {
    ok: items.filter((item) => gradeOf(item) === "ok" && item.question.status !== "approved").length,
    review: items.filter((item) => gradeOf(item) === "review").length,
    bad: items.filter((item) => gradeOf(item) === "bad").length,
  };

  if (!queue.length) {
    return (
      <div className={`drop-zone ${dragging ? "drop-active" : ""}`}>
        <p>{dragging ? "松手开始导入" : copy.importEmpty}</p>
        <button className="btn-prominent" onClick={onImport}>
          {copy.chooseFile}
        </button>
      </div>
    );
  }

  const selectedImport = queue.find((group) =>
    group.items.some((item) => item.question.id === selectedId),
  );

  async function requestDeleteImport(importId: number) {
    setError(null);
    try {
      const preview = await previewDeleteImport(importId);
      const names = preview.exams.map((exam) => exam.title).join("、");
      setPendingDelete({
        kind: "import",
        id: importId,
        force: preview.exams.length > 0,
        title: "删除这次导入？",
        message: names
          ? `这次导入的题目正在这些试卷里使用：${names}。删除后这些试卷会缺题，仍要删除整次导入吗？可以用 ⌘Z 撤销。`
          : "删除这次导入的全部题目？删除后可以用 ⌘Z 撤销。",
      });
    } catch (err) {
      setError(String(err));
    }
  }

  async function requestDeleteQuestion(questionId: number) {
    setError(null);
    try {
      const preview = await previewDeleteQuestion(questionId);
      const names = preview.exams.map((exam) => exam.title).join("、");
      setPendingDelete({
        kind: "question",
        id: questionId,
        force: preview.exams.length > 0,
        title: "删除这道题？",
        message: names
          ? `这道题正在这些试卷里使用：${names}。删除后这些试卷会缺题，仍要删除吗？可以用 ⌘Z 撤销。`
          : "删除这道题？删除后可以用 ⌘Z 撤销。",
      });
    } catch (err) {
      setError(String(err));
    }
  }

  async function confirmPendingDelete() {
    if (!pendingDelete) return;
    setDeleting(true);
    setError(null);
    try {
      const undo =
        pendingDelete.kind === "import"
          ? await deleteImport(pendingDelete.id, pendingDelete.force)
          : await deleteQuestion(pendingDelete.id, pendingDelete.force);
      window.dispatchEvent(new CustomEvent("apforge-undo", { detail: undo }));
      setPendingDelete(null);
      await onSaved();
    } catch (err) {
      setError(String(err));
    } finally {
      setDeleting(false);
    }
  }

  return (
    <div className={`import-layout review-cards ${inspector ? "" : "inspector-hidden"}`}>
      <div className="pane" role="listbox" aria-label={copy.importQueue}>
        <div className="review-summary">
          <p>
            {items.length} 道题 · ● {items.filter((item) => gradeOf(item) === "ok").length} 正常 · ▲ {counts.review} 建议核对 · ✕ {counts.bad} 图片异常
          </p>
          <div className="chip-row">
            <button
              className={`btn ${filter === "all" ? "btn-selected" : ""}`}
              type="button"
              aria-pressed={filter === "all"}
              onClick={() => setFilter("all")}
            >
              全部
            </button>
            <button
              className={`btn ${filter === "review" ? "btn-selected" : ""}`}
              type="button"
              aria-pressed={filter === "review"}
              onClick={() => setFilter("review")}
            >
              建议核对
            </button>
            <button
              className={`btn ${filter === "bad" ? "btn-selected" : ""}`}
              type="button"
              aria-pressed={filter === "bad"}
              onClick={() => setFilter("bad")}
            >
              图片异常
            </button>
          </div>
          {selectedImport && counts.ok > 0 && (
            <button
              className="btn-prominent"
              type="button"
              disabled={batchApproving}
              onClick={async () => {
                setBatchApproving(true);
                setNote(null);
                setError(null);
                try {
                  const n = await approveCleanQuestions(selectedImport.import.id);
                  setNote(`已批量入库 ${n} 道题并更新搜索索引。`);
                  await onSaved();
                } catch (err) {
                  setError(String(err));
                } finally {
                  setBatchApproving(false);
                }
              }}
            >
              {batchApproving ? "正在批量入库并建索引…" : `一键通过 ${counts.ok} 道正常题并入库`}
            </button>
          )}
          {batchApproving && (
            <div className="inline-bar inline-bar-indeterminate" style={{ marginTop: 8 }}>
              <span />
            </div>
          )}
          {note && <p className="status-ok caption">{note}</p>}
          {error && <p className="status-error caption" role="alert">{error}</p>}
        </div>
        {queue.map((group) => (
          <div key={group.import.id}>
            <div className="queue-row muted">
              {group.import.source_name}{" "}
              <span>{statusLabel(group.import.status)}</span>
              {group.import.error_text && (
                <div className="status-error caption">{friendlyImportError(group.import.error_text)}</div>
              )}
            </div>
            <div style={{ padding: "0 12px 6px" }}>
              <button
                className="btn"
                type="button"
                onClick={() => void requestDeleteImport(group.import.id)}
              >
                删除这次导入
              </button>
            </div>
            {group.items
              .filter((item) => filter === "all" || gradeOf(item) === filter)
              .filter((item) =>
                `${group.import.source_name} ${item.question.stem_md}`.toLowerCase().includes(search.toLowerCase()),
              )
              .map((item, index) => (
                <button
                  key={item.question.id}
                  className="queue-row"
                  aria-selected={selectedId === item.question.id}
                  onClick={() => onSelect(item.question.id)}
                  style={{ paddingLeft: item.stimulus ? 24 : 12 }}
                >
                  {item.stimulus ? `${glossary.stimulusGroup} · ` : ""}
                  {kindLabel(item.question.kind)} {index + 1}{" "}
                  <span className={gradeOf(item) === "ok" ? "status-ok" : gradeOf(item) === "bad" ? "status-error" : "status-review"}>
                    {item.question.status === "approved" ? glossary.approved : gradeMark(gradeOf(item))}
                  </span>
                </button>
              ))}
          </div>
        ))}
      </div>
      <section className="preview" aria-label={copy.preview}>
        {selected ? (
          <QuestionCard item={selected} subjects={subjects} onSaved={onSaved} />
        ) : (
          <p className="muted">{copy.selectQuestion}</p>
        )}
      </section>
      {inspector && selected && selectedImport && (
        <aside className="pane inspector-pane" aria-label="原页对照">
          <OriginalPage importId={selectedImport.import.id} item={selected} />
          <div style={{ padding: 16 }}>
            <p className={gradeOf(selected) === "ok" ? "status-ok" : gradeOf(selected) === "bad" ? "status-error" : "status-review"}>
              {gradeMark(gradeOf(selected))}
            </p>
            {selected.question.flags.map((flag) => (
              <p key={flag} className="flag status-review">{flagText(flag)}</p>
            ))}
            <button
              className="btn"
              type="button"
              onClick={() => void requestDeleteQuestion(selected.question.id)}
            >
              删除这道题
            </button>
          </div>
        </aside>
      )}
      <ConfirmDialog
        open={!!pendingDelete}
        title={pendingDelete?.title ?? ""}
        message={pendingDelete?.message ?? ""}
        confirmLabel="确认删除"
        busy={deleting}
        busyLabel="正在删除…"
        onConfirm={() => void confirmPendingDelete()}
        onCancel={() => setPendingDelete(null)}
      />
    </div>
  );
}

function OriginalPage({ importId, item }: { importId: number; item: ReviewItem }) {
  const [url, setUrl] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setUrl(null);
    importSourceDataUrl(importId)
      .then((next) => {
        if (active) setUrl(next);
      })
      .catch(() => {
        if (active) setUrl(null);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [importId]);

  return (
    <div className="original-page">
      <h2>原页对照</h2>
      {loading ? (
        <div className="wizard-progress-box" role="status" style={{ marginBottom: 12 }}>
          <div className="inline-bar inline-bar-indeterminate">
            <span />
          </div>
          <p className="caption">正在读取原始 PDF 页面…</p>
        </div>
      ) : url ? (
        <PdfPreview dataUrl={url} label="原 PDF 页面" />
      ) : (
        <p className="caption">这份文件没有可显示的原页。下面是识别出的文字。</p>
      )}
      <KatexPreview markdown={item.question.stem_md} images={item.question.images} />
    </div>
  );
}

function QuestionCard({
  item,
  subjects,
  onSaved,
}: {
  item: ReviewItem;
  subjects: Subject[];
  onSaved: () => Promise<void>;
}) {
  const [draft, setDraft] = useState<QuestionEdit>(toEdit(item));
  const [sourceOpen, setSourceOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [approving, setApproving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(toEdit(item));
    setMessage(null);
    setSourceOpen(false);
  }, [item.question.id]);

  async function save(next = draft) {
    setSaving(true);
    setMessage(null);
    try {
      await saveQuestion(next);
      await onSaved();
      setMessage(copy.saved);
    } catch (err) {
      setMessage(String(err));
    } finally {
      setSaving(false);
    }
  }

  async function approve() {
    setApproving(true);
    setMessage(null);
    try {
      await approveQuestion(item.question.id);
      await onSaved();
      setMessage("已入库并建立搜索索引");
    } catch (err) {
      setMessage(String(err));
    } finally {
      setApproving(false);
    }
  }

  return (
    <div className="question-card">
      <p className="muted">
        {kindLabel(draft.kind)} · 第 {draft.unit || "—"} 单元 · {subjectLabel(item.question.subject_code, item.question.subject_code)}
      </p>
      {item.stimulus && (
        <div className="stimulus-block">
          <h2>{item.stimulus.title || copy.stimulus}</h2>
          <KatexPreview markdown={item.stimulus.body_md} images={item.stimulus.images} />
        </div>
      )}
      <KatexPreview markdown={draft.stem_md} images={item.question.images} />
      {draft.choices.map((choice) => (
        <label key={choice.key} className="choice-line">
          <input
            type="radio"
            name="answer"
            checked={draft.answer_key === choice.key}
            onChange={() => {
              const next = { ...draft, answer_key: choice.key };
              setDraft(next);
              void save(next);
            }}
          />
          <strong>{choice.key}.</strong>
          {isMissingPlaceholder(choice.text_md) ? (
            <span className="status-review">（选项内容缺失，请点击下方“展开补全选项”对照原页填写）</span>
          ) : (
            <KatexPreview markdown={choice.text_md} images={item.question.images} />
          )}
        </label>
      ))}
      {item.question.images.some((image) => image.missing) && (
        <p className="status-error">这张图没找到。可以在公式源码里改路径，或删掉这张图的引用。</p>
      )}
      {hasMissingText(item) && (
        <div className="wizard-alert status-review" role="alert" style={{ marginTop: 8 }}>
          检测到这道题有选项或题干内容在识别时缺失，请对照右侧“原页对照”补全后再入库。{" "}
          {!sourceOpen && (
            <button className="btn" type="button" onClick={() => setSourceOpen(true)}>
              展开补全选项
            </button>
          )}
        </div>
      )}
      <button className="btn" type="button" onClick={() => setSourceOpen((v) => !v)}>
        {sourceOpen ? "收起公式源码" : "编辑公式源码"}
      </button>
      {sourceOpen && (
        <div className="source-split">
          <label className="field">
            题干源码
            <textarea value={draft.stem_md} onChange={(e) => setDraft({ ...draft, stem_md: e.target.value })} />
          </label>
          <KatexPreview markdown={draft.stem_md} images={item.question.images} />
          {draft.choices.map((choice, index) => (
            <label className="field" key={`source-${choice.key}`}>
              选项 {choice.key} 源码
              <input
                aria-label={`选项 ${choice.key}`}
                value={choice.text_md}
                onChange={(e) => {
                  const choices = draft.choices.slice();
                  choices[index] = { ...choice, text_md: e.target.value };
                  setDraft({ ...draft, choices });
                }}
              />
            </label>
          ))}
        </div>
      )}
      <label className="field">
        {copy.unit}
        <input value={draft.unit ?? ""} onChange={(e) => setDraft({ ...draft, unit: e.target.value })} />
      </label>
      <label className="field">
        {copy.kind}
        <select value={draft.kind} onChange={(e) => setDraft({ ...draft, kind: e.target.value })}>
          <option value="mcq">{glossary.mcq}</option>
          <option value="frq">{glossary.frq}</option>
        </select>
      </label>
      <label className="field">
        {copy.subject}
        <select value={draft.subject_id} onChange={(e) => setDraft({ ...draft, subject_id: Number(e.target.value) })}>
          {subjects.map((subject) => (
            <option key={subject.id} value={subject.id}>
              {subjectLabel(subject.code, subject.name)}
            </option>
          ))}
        </select>
      </label>
      {(saving || approving) && (
        <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 8 }}>
          <span />
        </div>
      )}
      <div className="editor-actions">
        <button className="btn" type="button" disabled={saving || approving} onClick={() => void save()}>
          {saving ? "保存中…" : copy.saveEdits}
        </button>
        {item.question.status !== "approved" && (
          <button
            className="btn-prominent"
            type="button"
            disabled={saving || approving}
            onClick={() => void approve()}
          >
            {approving ? "入库中…" : glossary.approve}
          </button>
        )}
        {message && <span className="caption">{message}</span>}
      </div>
    </div>
  );
}

function toEdit(item: ReviewItem): QuestionEdit {
  return {
    id: item.question.id,
    subject_id: item.question.subject_id,
    kind: item.question.kind,
    stem_md: item.question.stem_md,
    choices: item.question.choices,
    answer_key: item.question.answer_key,
    scoring_notes_md: item.question.scoring_notes_md,
    explanation_md: item.question.explanation_md,
    unit: item.question.unit,
    skill: item.question.skill,
    difficulty: item.question.difficulty,
    tags: item.question.tags.filter((tag) => tag !== "missing-image" && tag !== "low-resolution"),
    source_year: item.question.source_year,
    alt_text: item.question.images[0]?.alt_text ?? "",
  };
}
