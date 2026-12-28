/**
 * Shows the small part of Markdown the help articles use: headings, paragraphs, lists, tables, bold, italics, code, links.
 * It builds elements and never HTML from text, so nothing in an article can run.
 */
import type { ReactNode } from "react";

export type Block =
  | { is: "heading"; level: number; text: string; id: string }
  | { is: "text"; text: string }
  | { is: "list"; ordered: boolean; items: string[] }
  | { is: "table"; head: string[]; rows: string[][] };

export function anchor(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .replace(/^-|-$/g, "");
}

const cells = (line: string) =>
  line
    .replace(/^\s*\||\|\s*$/g, "")
    .split("|")
    .map(c => c.trim());

export function parse(source: string): Block[] {
  const blocks: Block[] = [];
  for (const part of source.trim().split(/\n\s*\n/)) {
    const lines = part.split("\n");
    const first = lines[0] ?? "";
    const heading = /^(#{1,4}) (.+)$/.exec(first);
    if (heading) {
      const text = heading[2] ?? "";
      blocks.push({ is: "heading", level: heading[1]?.length ?? 1, text, id: anchor(text) });
      const rest = lines.slice(1).join("\n");
      if (rest.trim()) blocks.push(...parse(rest));
    } else if (first.startsWith("|") && /^\|[\s:|-]+\|$/.test(lines[1] ?? "")) {
      blocks.push({ is: "table", head: cells(first), rows: lines.slice(2).map(cells) });
    } else if (/^(-|\d+\.) /.test(first)) {
      const items: string[] = [];
      for (const line of lines) {
        const item = /^(?:-|\d+\.) (.*)$/.exec(line);
        if (item) items.push(item[1] ?? "");
        else items.push(`${items.pop() ?? ""} ${line.trim()}`);
      }
      blocks.push({ is: "list", ordered: /^\d/.test(first), items });
    } else {
      blocks.push({ is: "text", text: lines.map(l => l.trim()).join(" ") });
    }
  }
  return blocks;
}

type Follow = (to: string) => void;

const INLINE = /\*\*(.+?)\*\*|\*(.+?)\*|`(.+?)`|\[(.+?)\]\((.+?)\)/;

function inline(text: string, follow: Follow): ReactNode[] {
  const out: ReactNode[] = [];
  let rest = text;
  for (let i = 0; rest; i++) {
    const m = INLINE.exec(rest);
    if (!m) {
      out.push(rest);
      break;
    }
    if (m.index > 0) out.push(rest.slice(0, m.index));
    const [whole, bold, italic, code, label, to] = m;
    if (bold) out.push(<strong key={i}>{inline(bold, follow)}</strong>);
    else if (italic) out.push(<em key={i}>{inline(italic, follow)}</em>);
    else if (code) out.push(<kbd key={i}>{code}</kbd>);
    else if (label && to) {
      out.push(
        <button key={i} type="button" className="text-link" onClick={() => follow(to)}>
          {label}
        </button>,
      );
    }
    rest = rest.slice(m.index + whole.length);
  }
  return out;
}

export function Markdown({ blocks, follow }: { blocks: readonly Block[]; follow: Follow }) {
  return blocks.map((b, i) => <Part key={i} block={b} follow={follow} />);
}

function Part({ block: b, follow }: { block: Block; follow: Follow }): ReactNode {
  switch (b.is) {
    case "heading": {
      // The title of the panel is level 2, so the headings of an article come below it.
      const Tag = b.level <= 2 ? "h3" : "h4";
      return <Tag id={`help-${b.id}`}>{inline(b.text, follow)}</Tag>;
    }
    case "text":
      return <p>{inline(b.text, follow)}</p>;
    case "list": {
      const items = b.items.map((item, k) => <li key={k}>{inline(item, follow)}</li>);
      return b.ordered ? <ol>{items}</ol> : <ul>{items}</ul>;
    }
    case "table":
      return (
        <table>
          <thead>
            <tr>
              {b.head.map((c, k) => (
                <th key={k} scope="col">
                  {inline(c, follow)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {b.rows.map((row, k) => (
              <tr key={k}>
                {row.map((c, n) => (
                  <td key={n}>{inline(c, follow)}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      );
  }
}
