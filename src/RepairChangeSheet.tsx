import { KatexPreview } from "./KatexPreview";

export type RepairChange = {
  questionNumber: number | string | null;
  before: string;
  after: string;
};

export function RepairChangeSheet({
  change,
  onClose,
}: {
  change: RepairChange;
  onClose: () => void;
}) {
  return (
    <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="repair-title">
      <div className="wizard repair-sheet">
        <h1 id="repair-title">
          {change.questionNumber ? `第 ${change.questionNumber} 题的改动` : "排版改动"}
        </h1>
        <p className="caption">下面是修复前后的题目内容，方便核对公式是否改对。</p>
        <div className="repair-compare">
          <section>
            <h2>改前</h2>
            <KatexPreview markdown={readableSnippet(change.before)} images={[]} />
          </section>
          <section>
            <h2>改后</h2>
            <KatexPreview markdown={readableSnippet(change.after)} images={[]} />
          </section>
        </div>
        <div className="wizard-actions">
          <button className="btn-prominent" type="button" onClick={onClose}>
            关闭
          </button>
        </div>
      </div>
    </div>
  );
}

function readableSnippet(source: string): string {
  const trimmed = source.trim();
  if (!trimmed) return "（没有内容）";
  const evaluate = trimmed.match(/Evaluate\s+\$[^$]*\$\.?/);
  if (evaluate) return evaluate[0];
  const math = trimmed.match(/\$[^$]+\$/);
  if (math && trimmed.length > 240) return math[0];
  if (trimmed.length > 400) return `${trimmed.slice(0, 400)}…`;
  return trimmed;
}
