import katex from "katex";
import type { ImageAsset } from "./types";

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

function sanitizeMath(tex: string): string {
  return tex
    .replace(/[’‘′]/g, "'")
    .replace(/[”“″]/g, "''")
    .replace(/−/g, "-");
}

function renderInlineMath(source: string): string {
  const blocks: string[] = [];
  const pushMath = (tex: string, displayMode: boolean) => {
    const i = blocks.length;
    blocks.push(
      katex.renderToString(sanitizeMath(tex), {
        displayMode,
        throwOnError: false,
      }),
    );
    return `@@MATH${i}@@`;
  };

  // Preserve escaped currency `\$` so it doesn't open math mode
  let text = source.replace(/\\\$/g, "@@ESCAPED_DOLLAR@@");
  // Display math: `$$...$$` and `\[...\]`
  text = text.replace(/\$\$([\s\S]+?)\$\$/g, (_, tex: string) => pushMath(tex, true));
  text = text.replace(/\\\[([\s\S]+?)\\\]/g, (_, tex: string) => pushMath(tex, true));
  // Inline math: `\(...\)` and `$...$`
  text = text.replace(/\\\(([\s\S]+?)\\\)/g, (_, tex: string) => pushMath(tex, false));
  text = text.replace(/\$([^$\n]+?)\$/g, (_, tex: string) => pushMath(tex, false));

  let html = escapeHtml(text);
  // Basic bold/italic outside math
  html = html.replace(/\*\*([^*]+?)\*\*/g, "<strong>$1</strong>");
  html = html.replace(/(^|[^*])\*([^*\s][^*]*?[^*\s]|[^*\s])\*(?!\*)/g, "$1<em>$2</em>");
  html = html.replace(/@@ESCAPED_DOLLAR@@/g, "$");
  html = html.replace(/@@MATH(\d+)@@/g, (_, i: string) => blocks[Number(i)]);
  html = html.replace(/\n/g, "<br />");
  return html;
}

const SEP_CELL_RE = /^:?(?:-{2,}|—+|–+):?$/;
const COLLAPSED_SEP_RE = /\|\s*:?(?:-{2,}|—+|–+):?\s*(?:\|\s*:?(?:-{2,}|—+|–+):?\s*)+\|/;

function splitCellsOutsideMath(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  const cells: string[] = [];
  let cur = "";
  let inDollar = false;
  let inParen = false;
  let inBracket = false;
  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i];
    const next = trimmed[i + 1];
    if (ch === "\\" && next) {
      if (next === "(" && !inDollar && !inBracket) inParen = true;
      else if (next === ")" && inParen) inParen = false;
      else if (next === "[" && !inDollar && !inParen) inBracket = true;
      else if (next === "]" && inBracket) inBracket = false;
      cur += ch + next;
      i += 1;
      continue;
    }
    if (ch === "$" && !inParen && !inBracket) {
      inDollar = !inDollar;
      cur += ch;
      continue;
    }
    if (ch === "|" && !inDollar && !inParen && !inBracket) {
      cells.push(cur.trim());
      cur = "";
      continue;
    }
    cur += ch;
  }
  cells.push(cur.trim());
  return cells;
}

function isSeparatorRow(line: string): boolean {
  if (!line.includes("|")) return false;
  const cells = splitCellsOutsideMath(line);
  return cells.length > 0 && cells.every((c) => SEP_CELL_RE.test(c.trim()));
}

function renderHtmlTable(rows: string[][], hasHeader: boolean): string {
  const renderedRows = rows.map((row, idx) => {
    const tag = idx === 0 && hasHeader ? "th" : "td";
    const cells = row.map((c) => `<${tag}>${renderInlineMath(c)}</${tag}>`).join("");
    return `<tr>${cells}</tr>`;
  });
  return `<div class="md-table-wrap"><table class="md-table"><tbody>${renderedRows.join("")}</tbody></table></div>`;
}

function convertHtmlTables(source: string): string {
  return source.replace(/<table\b[^>]*>([\s\S]*?)<\/table>/gi, (whole) => {
    const rows: string[][] = [];
    let hasHeader = false;
    const trMatches = whole.matchAll(/<tr\b[^>]*>([\s\S]*?)<\/tr>/gi);
    for (const tr of trMatches) {
      const cells: string[] = [];
      const cellMatches = tr[1].matchAll(/<(th|td)\b[^>]*>([\s\S]*?)<\/(?:th|td)>/gi);
      for (const cell of cellMatches) {
        if (cell[1].toLowerCase() === "th") hasHeader = true;
        const text = cell[2]
          .replace(/<[^>]+>/g, " ")
          .replace(/&nbsp;/g, " ")
          .replace(/&amp;/g, "&")
          .replace(/&lt;/g, "<")
          .replace(/&gt;/g, ">")
          .trim();
        cells.push(text);
      }
      if (cells.length > 0) rows.push(cells);
    }
    if (rows.length === 0) return renderInlineMath(whole);
    return `@@TABLE:${encodeURIComponent(renderHtmlTable(rows, hasHeader || rows.length >= 2))}@@`;
  });
}

function renderRichBlock(source: string): string {
  const tablePlaceholders: string[] = [];
  const withHtmlTables = convertHtmlTables(source).replace(
    /@@TABLE:([^@]+)@@/g,
    (_, encoded: string) => {
      const idx = tablePlaceholders.length;
      tablePlaceholders.push(decodeURIComponent(encoded));
      return `\n@@BLOCK_TBL_${idx}@@\n`;
    },
  );

  const lines = withHtmlTables.replace(/\r\n/g, "\n").split("\n");
  const out: string[] = [];
  let proseBuf: string[] = [];

  const flushProse = () => {
    if (proseBuf.length > 0) {
      out.push(renderInlineMath(proseBuf.join("\n")));
      proseBuf = [];
    }
  };

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const placeholder = line.trim().match(/^@@BLOCK_TBL_(\d+)@@$/);
    if (placeholder) {
      flushProse();
      out.push(tablePlaceholders[Number(placeholder[1])]);
      continue;
    }

    // Collapsed single-line Markdown table (`| x | 1 | |---|---| | f(x) | -2 |`)
    const collapsed = line.match(COLLAPSED_SEP_RE);
    if (collapsed && collapsed.index != null) {
      const start = line.slice(0, collapsed.index).indexOf("|");
      const end = line.lastIndexOf("|");
      if (start >= 0 && end > start) {
        const before = line.slice(0, start).trim();
        const tableSlice = line.slice(start, end + 1);
        const after = line.slice(end + 1).trim();
        const rawRows = tableSlice.split(/\|\s+\|/).map((r) => {
          const t = r.trim();
          return `${t.startsWith("|") ? "" : "|"}${t}${t.endsWith("|") ? "" : "|"}`;
        });
        const sepIdx = rawRows.findIndex(isSeparatorRow);
        if (sepIdx >= 0 && rawRows.length >= 3) {
          flushProse();
          if (before) out.push(renderInlineMath(before));
          const dataRows = rawRows
            .filter((_, idx) => idx !== sepIdx)
            .map(splitCellsOutsideMath);
          out.push(renderHtmlTable(dataRows, sepIdx > 0));
          if (after) out.push(renderInlineMath(after));
          continue;
        }
      }
    }

    // Multi-line Markdown pipe table
    if (i + 1 < lines.length && line.includes("|") && isSeparatorRow(lines[i + 1])) {
      flushProse();
      const rows: string[][] = [splitCellsOutsideMath(line)];
      i += 2;
      while (i < lines.length && lines[i].trim().includes("|")) {
        rows.push(splitCellsOutsideMath(lines[i]));
        i += 1;
      }
      i -= 1;
      out.push(renderHtmlTable(rows, true));
      continue;
    }

    proseBuf.push(line);
  }
  flushProse();
  return out.join("");
}

export function KatexPreview({
  markdown,
  images,
}: {
  markdown: string;
  images: ImageAsset[];
}) {
  const byId = new Map(images.map((img) => [img.id, img]));
  const parts = markdown.split(/(!\[[^\]]*\]\([^)]+\))/g);
  return (
    <span className="katex-preview">
      {parts.map((part, index) => {
        const match = part.match(/^!\[([^\]]*)\]\(([^)]+)\)$/);
        if (!match) {
          return (
            <span
              key={index}
              dangerouslySetInnerHTML={{ __html: renderRichBlock(part) }}
            />
          );
        }
        const alt = match[1];
        const ref = match[2];
        const idMatch = ref.match(/^apforge:\/\/image\/(\d+)$/);
        const image = idMatch ? byId.get(Number(idMatch[1])) : undefined;
        if (!image || image.missing || !image.data_url) {
          return (
            <p key={index} className="status-error flag">
              这张图没找到：{alt || ref}
            </p>
          );
        }
        return (
          <figure key={index} className="figure">
            <img src={image.data_url} alt={image.alt_text || alt || "Question figure"} />
            <figcaption className="caption">
              {image.alt_text || alt}
              {image.width && image.height
                ? ` · ${image.width}×${image.height}`
                : ""}
              {image.aspect_ratio ? ` · ${image.aspect_ratio.toFixed(2)}:1` : ""}
              {image.low_resolution ? " · Low resolution" : ""}
            </figcaption>
          </figure>
        );
      })}
    </span>
  );
}
