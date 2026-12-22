import { useEffect, useMemo, useRef, useState } from "react";
import {
  deleteQuestion,
  previewDeleteQuestion,
  saveQuestion,
  searchBank,
  similarQuestions,
  startReindex,
  waitForTask,
} from "./api";
import { ConfirmDialog } from "./ConfirmDialog";
import { kindLabel, subjectLabel } from "./copy/zh-Hans";
import { KatexPreview } from "./KatexPreview";
import type {
  BankSearchQuery,
  QuestionEdit,
  QuestionRecord,
  SearchHit,
  Subject,
} from "./types";

type Filters = {
  subject_id: number | null;
  unit: string | null;
  kind: string | null;
  has_image: boolean | null;
  difficulty: number | null;
};

const EMPTY_FILTERS: Filters = {
  subject_id: null,
  unit: null,
  kind: null,
  has_image: null,
  difficulty: null,
};

export function QuestionBank({
  search,
  inspector,
  subjects,
  units,
  onGoImport,
  onChanged,
  onAddToExam,
}: {
  search: string;
  inspector: boolean;
  subjects: Subject[];
  units: string[];
  onGoImport: () => void;
  onChanged: () => Promise<void>;
  onAddToExam: (questionId: number) => void;
}) {
  const [filters, setFilters] = useState<Filters>(EMPTY_FILTERS);
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [similar, setSimilar] = useState<SearchHit[]>([]);
  const [loadingSimilar, setLoadingSimilar] = useState(false);
  const [sort, setSort] = useState("id");
  const [sortDir, setSortDir] = useState<"asc" | "desc">("desc");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [hasLoadedOnce, setHasLoadedOnce] = useState(false);
  const [reindexing, setReindexing] = useState(false);
  const [editing, setEditing] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const [bankQuery, setBankQuery] = useState(search);
  const [pendingDelete, setPendingDelete] = useState<{
    id: number;
    force: boolean;
    message: string;
  } | null>(null);
  const [deleting, setDeleting] = useState(false);

  const examples = ["求导的实际意义", "带图的简答题", "第 6 单元积分应用"];

  const selected = useMemo(
    () => hits.find((hit) => hit.question.id === selectedId)?.question ?? null,
    [hits, selectedId],
  );

  // Support macOS menu bar "加入试卷" while viewing Question Bank
  const selectedRef = useRef<number | null>(null);
  selectedRef.current = selected?.id ?? null;
  const onAddRef = useRef(onAddToExam);
  onAddRef.current = onAddToExam;
  useEffect(() => {
    const handler = () => {
      if (selectedRef.current) onAddRef.current(selectedRef.current);
    };
    window.addEventListener("apforge-add-selected-to-exam", handler);
    return () => window.removeEventListener("apforge-add-selected-to-exam", handler);
  }, []);

  useEffect(() => {
    const query: BankSearchQuery = {
      query: bankQuery,
      subject_id: filters.subject_id,
      unit: filters.unit,
      kind: filters.kind,
      has_image: filters.has_image,
      difficulty: filters.difficulty,
      mode: null,
      sort,
      sort_dir: sortDir,
    };
    let cancelled = false;
    setLoading(true);
    const handle = window.setTimeout(() => {
      searchBank(query)
        .then((next) => {
          if (cancelled) return;
          setHits(next);
          setError(null);
          setHasLoadedOnce(true);
          setSelectedId((current) => {
            if (current && next.some((hit) => hit.question.id === current)) return current;
            return next[0]?.question.id ?? null;
          });
        })
        .catch((err) => {
          if (!cancelled) setError(String(err));
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 250);
    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [bankQuery, filters, sort, sortDir, reloadKey]);

  useEffect(() => {
    if (!selectedId) {
      setSimilar([]);
      setLoadingSimilar(false);
      return;
    }
    let cancelled = false;
    setLoadingSimilar(true);
    similarQuestions(selectedId)
      .then((next) => {
        if (!cancelled) setSimilar(next);
      })
      .catch(() => {
        if (!cancelled) setSimilar([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingSimilar(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedId, reloadKey]);

  function toggleSort(column: string) {
    if (sort === column) {
      setSortDir((dir) => (dir === "asc" ? "desc" : "asc"));
    } else {
      setSort(column);
      setSortDir(column === "stem" || column === "kind" || column === "unit" ? "asc" : "desc");
    }
  }

  async function triggerReindex() {
    setReindexing(true);
    setError(null);
    try {
      const handle = await startReindex();
      window.dispatchEvent(new CustomEvent("apforge-task-open"));
      await waitForTask(handle.taskId);
      setReloadKey((k) => k + 1);
    } catch (err) {
      const text = String(err).replace(/^Error:\s*/, "");
      if (!text.includes("已取消")) setError(text);
    } finally {
      setReindexing(false);
    }
  }

  async function requestDelete(id: number) {
    setError(null);
    try {
      const preview = await previewDeleteQuestion(id);
      const names = preview.exams.map((exam) => exam.title).join("、");
      setPendingDelete({
        id,
        force: preview.exams.length > 0,
        message: names
          ? `这道题正在这些试卷里使用：${names}。删除后这些试卷会缺题，仍要删除吗？可以用 ⌘Z 撤销。`
          : "删除这道题？删除后可以用 ⌘Z 撤销。",
      });
    } catch (err) {
      setError(String(err));
    }
  }

  async function confirmDelete() {
    if (!pendingDelete) return;
    setDeleting(true);
    try {
      const undo = await deleteQuestion(pendingDelete.id, pendingDelete.force);
      window.dispatchEvent(new CustomEvent("apforge-undo", { detail: undo }));
      setPendingDelete(null);
      await onChanged();
      setReloadKey((value) => value + 1);
    } catch (err) {
      setError(String(err));
    } finally {
      setDeleting(false);
    }
  }

  const bankEmpty = !loading && hasLoadedOnce && hits.length === 0 && !bankQuery && filtersAreEmpty(filters);

  if (bankEmpty) {
    return (
      <div className="empty">
        <p>题库还是空的。导入一份试卷，核对后就会出现在这里。</p>
        <button className="btn-prominent" onClick={onGoImport}>
          导入试卷
        </button>
      </div>
    );
  }

  return (
    <div className={`bank-layout ${inspector && selected ? "detail-open" : "inspector-hidden"}`}>
      <div className="pane bank-table-pane">
        <div className="bank-search">
          <input
            type="search"
            value={bankQuery}
            placeholder="描述你要找的题，例如：带 v-t 图像的第 3 单元选择题"
            aria-label="描述你要找的题"
            onChange={(e) => setBankQuery(e.target.value)}
          />
          <button
            className="btn"
            type="button"
            disabled={reindexing}
            onClick={() => void triggerReindex()}
            title="切换向量模型后，为全部已入库题目重新生成语义索引"
          >
            {reindexing ? "索引中…" : "重建索引"}
          </button>
        </div>
        <div className="chip-row">
          <span className="caption">试试：</span>
          {examples.map((example) => (
            <button key={example} className="btn" type="button" onClick={() => setBankQuery(example)}>
              {example}
            </button>
          ))}
        </div>
        <div className="chip-row">
          <select
            aria-label="科目"
            value={filters.subject_id ?? ""}
            onChange={(e) => setFilters({ ...filters, subject_id: e.target.value ? Number(e.target.value) : null })}
          >
            <option value="">全部科目</option>
            {subjects.map((subject) => (
              <option key={subject.id} value={subject.id}>
                {subjectLabel(subject.code, subject.name)}
              </option>
            ))}
          </select>
          <select
            aria-label="题型"
            value={filters.kind ?? ""}
            onChange={(e) => setFilters({ ...filters, kind: e.target.value || null })}
          >
            <option value="">全部题型</option>
            <option value="mcq">选择题</option>
            <option value="frq">简答题</option>
          </select>
          <select
            aria-label="单元"
            value={filters.unit ?? ""}
            onChange={(e) => setFilters({ ...filters, unit: e.target.value || null })}
          >
            <option value="">全部单元</option>
            {units.map((unit) => (
              <option key={unit} value={unit}>第 {unit} 单元</option>
            ))}
          </select>
          <button
            className={`btn ${filters.has_image ? "btn-selected" : ""}`}
            type="button"
            aria-pressed={filters.has_image === true}
            onClick={() => setFilters({ ...filters, has_image: filters.has_image ? null : true })}
          >
            有配图
          </button>
          {!filtersAreEmpty(filters) && (
            <button className="btn" type="button" onClick={() => setFilters(EMPTY_FILTERS)}>
              清除全部
            </button>
          )}
        </div>
        <div className="bank-status-bar" role="status">
          <span className="caption">
            {loading ? "正在检索题库…" : `共 ${hits.length} 道题`}
          </span>
          {loading && (
            <div className="inline-bar inline-bar-indeterminate bank-status-progress">
              <span />
            </div>
          )}
        </div>
        {error && (
          <p className="status-error error-banner" role="alert">
            {error}
          </p>
        )}
        {loading && !hasLoadedOnce && (
          <div className="skeleton-list" aria-hidden="true">
            <div className="skeleton-row" />
            <div className="skeleton-row" />
            <div className="skeleton-row" />
          </div>
        )}
        {!loading && hits.length === 0 && (
          <div className="empty">
            <p>没有找到符合条件的题目。</p>
            <button className="btn" type="button" onClick={() => { setBankQuery(""); setFilters(EMPTY_FILTERS); }}>
              清除全部筛选
            </button>
          </div>
        )}
        {hits.length > 0 && (
          <table className="bank-table">
            <thead>
              <tr>
                <th scope="col">配图</th>
                <SortHeader label="题干" column="stem" sort={sort} dir={sortDir} onSort={toggleSort} />
                <SortHeader label="题型" column="kind" sort={sort} dir={sortDir} onSort={toggleSort} />
                <SortHeader label="单元" column="unit" sort={sort} dir={sortDir} onSort={toggleSort} />
                <SortHeader
                  label="难度"
                  column="difficulty"
                  sort={sort}
                  dir={sortDir}
                  onSort={toggleSort}
                />
              </tr>
            </thead>
            <tbody>
              {hits.map((hit) => (
                <BankRow
                  key={hit.question.id}
                  question={hit.question}
                  selected={selectedId === hit.question.id}
                  onSelect={() => {
                    setSelectedId(hit.question.id);
                    setEditing(false);
                  }}
                />
              ))}
            </tbody>
          </table>
        )}
      </div>
      {inspector && selected && (
        <aside className="pane inspector-pane bank-inspector bank-detail-slide" aria-label="详情">
          <div className="inspector-body">
            <BankInspector
              question={selected}
              subjects={subjects}
              similar={similar}
              loadingSimilar={loadingSimilar}
              editing={editing}
              onEdit={() => setEditing(true)}
              onCancel={() => setEditing(false)}
              onSelectSimilar={(id) => {
                setSelectedId(id);
                setEditing(false);
              }}
              onSaved={async () => {
                setEditing(false);
                await onChanged();
                setReloadKey((value) => value + 1);
              }}
              onAddToExam={() => onAddToExam(selected.id)}
              onDelete={() => void requestDelete(selected.id)}
            />
          </div>
        </aside>
      )}
      <ConfirmDialog
        open={!!pendingDelete}
        title="删除这道题？"
        message={pendingDelete?.message ?? ""}
        confirmLabel="确认删除"
        busy={deleting}
        busyLabel="正在删除…"
        onConfirm={() => void confirmDelete()}
        onCancel={() => setPendingDelete(null)}
      />
    </div>
  );
}

function SortHeader({
  label,
  column,
  sort,
  dir,
  onSort,
}: {
  label: string;
  column: string;
  sort: string;
  dir: "asc" | "desc";
  onSort: (column: string) => void;
}) {
  const active = sort === column;
  return (
    <th scope="col" aria-sort={active ? (dir === "asc" ? "ascending" : "descending") : "none"}>
      <button type="button" className="sort-btn" onClick={() => onSort(column)}>
        {label}
        {active ? (dir === "asc" ? " ↑" : " ↓") : ""}
      </button>
    </th>
  );
}

function BankRow({
  question,
  selected,
  onSelect,
}: {
  question: QuestionRecord;
  selected: boolean;
  onSelect: () => void;
}) {
  const thumb = question.images.find((image) => image.data_url && !image.missing);
  return (
    <tr
      className={selected ? "selected" : undefined}
      aria-selected={selected}
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onSelect();
        }
      }}
    >
      <td className="thumb-cell">
        {thumb?.data_url ? (
          <img
            className="thumb"
            src={thumb.data_url}
            alt={thumb.alt_text || "Question figure"}
          />
        ) : (
          <span className="caption" />
        )}
      </td>
      <td className="stem-cell">
        <KatexPreview markdown={truncateStem(question.stem_md)} images={question.images} />
      </td>
      <td>{kindLabel(question.kind)}</td>
      <td>{question.unit || "—"}</td>
      <td>{question.difficulty ?? "—"}</td>
    </tr>
  );
}

function BankInspector({
  question,
  subjects,
  similar,
  loadingSimilar,
  editing,
  onEdit,
  onCancel,
  onSelectSimilar,
  onSaved,
  onAddToExam,
  onDelete,
}: {
  question: QuestionRecord;
  subjects: Subject[];
  similar: SearchHit[];
  loadingSimilar: boolean;
  editing: boolean;
  onEdit: () => void;
  onCancel: () => void;
  onSelectSimilar: (id: number) => void;
  onSaved: () => Promise<void>;
  onAddToExam: () => void;
  onDelete: () => void;
}) {
  return (
    <div className="bank-detail">
      <h2>本题</h2>
      <p className="status-ok">已入库</p>
      <p className="muted">
        {kindLabel(question.kind)} · 单元 {question.unit || "—"} ·{" "}
        {subjectLabel(question.subject_code, question.subject_code)}
        {question.difficulty ? ` · 难度 ${question.difficulty}` : ""}
      </p>
      {!editing && (
        <>
          <div className="detail-preview">
            <KatexPreview markdown={question.stem_md} images={question.images} />
            {question.choices.map((choice) => (
              <div key={choice.key} className="choice-line">
                <strong>{choice.key}.</strong>{" "}
                <KatexPreview markdown={choice.text_md} images={question.images} />
              </div>
            ))}
          </div>
          {question.images.map((image) => (
            <figure key={image.id} className="figure">
              {image.data_url && !image.missing ? (
                <img src={image.data_url} alt={image.alt_text || "Bound figure"} />
              ) : (
                <p className="status-error">图片缺失</p>
              )}
              <figcaption className="caption">{image.alt_text || image.rel_path}</figcaption>
            </figure>
          ))}
          <h3>答案</h3>
          <KatexPreview markdown={question.answer_key || "尚未填写答案。"} images={[]} />
          <h3>解析</h3>
          <KatexPreview
            markdown={question.explanation_md || question.scoring_notes_md || "尚未填写解析。"}
            images={[]}
          />
          <div className="editor-actions">
            <button className="btn" type="button" onClick={onEdit}>
              编辑
            </button>
            <button className="btn" type="button" onClick={onAddToExam}>
              加入试卷
            </button>
            <button className="btn" type="button" onClick={onDelete}>
              删除
            </button>
          </div>
        </>
      )}
      {editing && (
        <BankEditor question={question} subjects={subjects} onCancel={onCancel} onSaved={onSaved} />
      )}
      <h3>相似题目</h3>
      {loadingSimilar && (
        <div role="status" style={{ marginBottom: 8 }}>
          <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 4 }}>
            <span />
          </div>
          <p className="caption" style={{ margin: 0 }}>正在检索相似题目…</p>
        </div>
      )}
      {!loadingSimilar && similar.length === 0 && (
        <p className="caption">题库里暂时没有相似的题。</p>
      )}
      {!loadingSimilar &&
        similar.map((hit) => (
          <button
            key={hit.question.id}
            type="button"
            className="queue-row"
            onClick={() => onSelectSimilar(hit.question.id)}
          >
            <KatexPreview markdown={truncateStem(hit.question.stem_md)} images={hit.question.images} />
          </button>
        ))}
    </div>
  );
}

function BankEditor({
  question,
  subjects,
  onCancel,
  onSaved,
}: {
  question: QuestionRecord;
  subjects: Subject[];
  onCancel: () => void;
  onSaved: () => Promise<void>;
}) {
  const [draft, setDraft] = useState<QuestionEdit>(toBankEdit(question));
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(toBankEdit(question));
    setMessage(null);
  }, [question.id]);

  async function save() {
    setSaving(true);
    setMessage(null);
    try {
      await saveQuestion(draft);
      await onSaved();
      setMessage("已保存");
    } catch (err) {
      setMessage(String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      {saving && (
        <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 8 }}>
          <span />
        </div>
      )}
      <div className="editor-actions">
        <button className="btn-prominent" type="submit" disabled={saving}>
          {saving ? "保存中…" : "保存修改"}
        </button>
        <button className="btn" type="button" disabled={saving} onClick={onCancel}>
          取消
        </button>
        {message && <span className="caption">{message}</span>}
      </div>
      <label className="field">
        题干
        <textarea
          value={draft.stem_md}
          onChange={(e) => setDraft({ ...draft, stem_md: e.target.value })}
        />
      </label>
      {draft.kind === "mcq" &&
        draft.choices.map((choice, index) => (
          <label className="field" key={choice.key}>
            选项 {choice.key}
            <textarea
              value={choice.text_md}
              onChange={(e) => {
                const choices = draft.choices.slice();
                choices[index] = { ...choice, text_md: e.target.value };
                setDraft({ ...draft, choices });
              }}
            />
          </label>
        ))}
      <label className="field">
        答案
        <input
          value={draft.answer_key ?? ""}
          onChange={(e) => setDraft({ ...draft, answer_key: e.target.value })}
        />
      </label>
      <label className="field">
        解析
        <textarea
          value={draft.explanation_md ?? ""}
          onChange={(e) => setDraft({ ...draft, explanation_md: e.target.value })}
        />
      </label>
      <label className="field">
        科目
        <select
          value={draft.subject_id}
          onChange={(e) => setDraft({ ...draft, subject_id: Number(e.target.value) })}
        >
          {subjects.map((subject) => (
            <option key={subject.id} value={subject.id}>
              {subjectLabel(subject.code, subject.name)}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        题型
        <select value={draft.kind} onChange={(e) => setDraft({ ...draft, kind: e.target.value })}>
          <option value="mcq">选择题</option>
          <option value="frq">简答题</option>
        </select>
      </label>
      <label className="field">
        单元
        <input value={draft.unit ?? ""} onChange={(e) => setDraft({ ...draft, unit: e.target.value })} />
      </label>
      <label className="field">
        难度
        <input
          type="number"
          min={1}
          max={5}
          value={draft.difficulty ?? ""}
          onChange={(e) =>
            setDraft({ ...draft, difficulty: e.target.value ? Number(e.target.value) : null })
          }
        />
      </label>
    </form>
  );
}

function toBankEdit(question: QuestionRecord): QuestionEdit {
  return {
    id: question.id,
    subject_id: question.subject_id,
    kind: question.kind,
    stem_md: question.stem_md,
    choices: question.choices,
    answer_key: question.answer_key,
    scoring_notes_md: question.scoring_notes_md,
    explanation_md: question.explanation_md,
    unit: question.unit,
    skill: question.skill,
    difficulty: question.difficulty,
    tags: question.tags.filter((tag) => tag !== "missing-image" && tag !== "low-resolution"),
    source_year: question.source_year,
    alt_text: question.images[0]?.alt_text ?? "",
  };
}

function truncateStem(stem: string): string {
  const cleaned = stem.replace(/!\[[^\]]*\]\([^)]+\)/g, "").trim();
  return cleaned.length > 160 ? `${cleaned.slice(0, 160)}…` : cleaned;
}

function filtersAreEmpty(filters: Filters): boolean {
  return (
    filters.subject_id === null &&
    filters.unit === null &&
    filters.kind === null &&
    filters.has_image === null &&
    filters.difficulty === null
  );
}
