import { useEffect, useMemo, useState } from "react";
import {
  deleteQuestion,
  previewDeleteQuestion,
  saveQuestion,
  searchBank,
  similarQuestions,
} from "./api";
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
  const [sort, setSort] = useState("id");
  const [sortDir, setSortDir] = useState<"asc" | "desc">("desc");
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [editing, setEditing] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);

  const selected = useMemo(
    () => hits.find((hit) => hit.question.id === selectedId)?.question ?? null,
    [hits, selectedId],
  );

  useEffect(() => {
    const query: BankSearchQuery = {
      query: search,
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
    }, 120);
    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [search, filters, sort, sortDir, reloadKey]);

  useEffect(() => {
    if (!selectedId) {
      setSimilar([]);
      return;
    }
    similarQuestions(selectedId)
      .then(setSimilar)
      .catch(() => setSimilar([]));
  }, [selectedId, hits]);

  function toggleSort(column: string) {
    if (sort === column) {
      setSortDir((dir) => (dir === "asc" ? "desc" : "asc"));
    } else {
      setSort(column);
      setSortDir(column === "stem" || column === "kind" || column === "unit" ? "asc" : "desc");
    }
  }

  const bankEmpty = !loading && hits.length === 0 && !search && filtersAreEmpty(filters);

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
    <div className={`bank-layout ${inspector ? "" : "inspector-hidden"}`}>
      <div className="pane bank-table-pane">
        {error && (
          <p className="status-error error-banner" role="alert">
            {error}
          </p>
        )}
        {loading && <p className="caption bank-status">正在搜索…</p>}
        {!loading && hits.length === 0 && (
          <div className="empty">
            <p>没有找到符合条件的题目。</p>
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
                <SortHeader label="状态" column="status" sort={sort} dir={sortDir} onSort={toggleSort} />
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
      {inspector && (
        <aside className="pane inspector-pane bank-inspector" aria-label="详情">
          <div className="inspector-body">
            <h2>筛选</h2>
            <label className="field">
              科目
              <select
                value={filters.subject_id ?? ""}
                onChange={(e) =>
                  setFilters({
                    ...filters,
                    subject_id: e.target.value ? Number(e.target.value) : null,
                  })
                }
              >
                <option value="">全部科目</option>
                {subjects.map((subject) => (
                  <option key={subject.id} value={subject.id}>
                    {subject.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              题型
              <select
                value={filters.kind ?? ""}
                onChange={(e) => setFilters({ ...filters, kind: e.target.value || null })}
              >
                <option value="">全部题型</option>
                <option value="mcq">选择题</option>
                <option value="frq">简答题</option>
              </select>
            </label>
            <label className="field">
              单元
              <select
                value={filters.unit ?? ""}
                onChange={(e) => setFilters({ ...filters, unit: e.target.value || null })}
              >
                <option value="">全部单元</option>
                {units.map((unit) => (
                  <option key={unit} value={unit}>
                    {unit}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              配图
              <select
                value={filters.has_image === null ? "" : filters.has_image ? "yes" : "no"}
                onChange={(e) =>
                  setFilters({
                    ...filters,
                    has_image: e.target.value === "" ? null : e.target.value === "yes",
                  })
                }
              >
                <option value="">不限</option>
                <option value="yes">有配图</option>
                <option value="no">无配图</option>
              </select>
            </label>
            <label className="field">
              难度
              <select
                value={filters.difficulty ?? ""}
                onChange={(e) =>
                  setFilters({
                    ...filters,
                    difficulty: e.target.value ? Number(e.target.value) : null,
                  })
                }
              >
                <option value="">不限难度</option>
                {[1, 2, 3, 4, 5].map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </select>
            </label>
            <button className="btn" type="button" onClick={() => setFilters(EMPTY_FILTERS)}>
              清除全部
            </button>

            {selected && (
              <BankInspector
                question={selected}
                subjects={subjects}
                similar={similar}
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
                onDelete={async () => {
                  const preview = await previewDeleteQuestion(selected.id);
                  const names = preview.exams.map((exam) => exam.title).join("、");
                  const message = names
                    ? `这道题正在这些试卷里使用：${names}。删除后这些试卷会缺题。仍要删除吗？`
                    : "删除这道题？可以用 ⌘Z 撤销。";
                  if (!window.confirm(message)) return;
                  const undo = await deleteQuestion(selected.id, preview.exams.length > 0);
                  window.dispatchEvent(new CustomEvent("apforge-undo", { detail: undo }));
                  setReloadKey((value) => value + 1);
                }}
              />
            )}
          </div>
        </aside>
      )}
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
          <span className="caption">No figure</span>
        )}
      </td>
      <td className="stem-cell">
        <KatexPreview markdown={truncateStem(question.stem_md)} images={question.images} />
      </td>
      <td>{question.kind.toUpperCase()}</td>
      <td>{question.unit || "—"}</td>
      <td>{question.difficulty ?? "—"}</td>
      <td>
        <span className="status-ok">已入库</span>
      </td>
    </tr>
  );
}

function BankInspector({
  question,
  subjects,
  similar,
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
  editing: boolean;
  onEdit: () => void;
  onCancel: () => void;
  onSelectSimilar: (id: number) => void;
  onSaved: () => Promise<void>;
  onAddToExam: () => void;
  onDelete: () => Promise<void>;
}) {
  return (
    <div className="bank-detail">
      <h2>本题</h2>
      <p className="status-ok">已入库</p>
      <p className="muted">
        {question.kind.toUpperCase()} · 单元 {question.unit || "—"} · {question.subject_code}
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
            <button className="btn" type="button" onClick={() => void onDelete()}>
              删除
            </button>
          </div>
        </>
      )}
      {editing && (
        <BankEditor question={question} subjects={subjects} onCancel={onCancel} onSaved={onSaved} />
      )}
      <h3>相似题目</h3>
      {similar.length === 0 && <p className="caption">题库里暂时没有相似的题。</p>}
      {similar.map((hit) => (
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
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    setDraft(toBankEdit(question));
    setMessage(null);
  }, [question.id]);

  async function save() {
    setMessage(null);
    try {
      await saveQuestion(draft);
      await onSaved();
      setMessage("已保存");
    } catch (err) {
      setMessage(String(err));
    }
  }

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <div className="editor-actions">
        <button className="btn-prominent" type="submit">
          保存修改
        </button>
        <button className="btn" type="button" onClick={onCancel}>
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
              {subject.name}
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
