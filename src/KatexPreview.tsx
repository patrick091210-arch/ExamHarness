import katex from "katex";
import type { ImageAsset } from "./types";

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

function renderMath(source: string): string {
  const blocks: string[] = [];
  let html = source.replace(/\$\$([\s\S]+?)\$\$/g, (_, tex: string) => {
    const i = blocks.length;
    blocks.push(
      katex.renderToString(tex, { displayMode: true, throwOnError: false }),
    );
    return `@@MATH${i}@@`;
  });
  html = html.replace(/\$([^$]+?)\$/g, (_, tex: string) => {
    const i = blocks.length;
    blocks.push(katex.renderToString(tex, { displayMode: false, throwOnError: false }));
    return `@@MATH${i}@@`;
  });
  html = escapeHtml(html).replace(/@@MATH(\d+)@@/g, (_, i: string) => blocks[Number(i)]);
  html = html.replace(/\n/g, "<br />");
  return html;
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
              dangerouslySetInnerHTML={{ __html: renderMath(part) }}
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
              Missing image: {alt || ref}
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
