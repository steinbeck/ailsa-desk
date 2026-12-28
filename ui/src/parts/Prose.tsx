/**
 * Text of an AI with the few marks it likes to use: paragraphs, lists, tables, bold, code. Everything else stays as it is
 * written. It only ever makes elements from text, never markup from text, and links are not made at all.
 */
import { Fragment, type ReactNode } from "react";
import "./prose.css";

const MARKS = /(\*\*[^*\n]+\*\*|`[^`\n]+`)/;

function inline(text: string): ReactNode[] {
  return text.split(MARKS).map((piece, n) => {
    if (/^\*\*.+\*\*$/s.test(piece)) return <strong key={n}>{inline(piece.slice(2, -2))}</strong>;
    if (/^`.+`$/s.test(piece)) return <code key={n}>{piece.slice(1, -1)}</code>;
    return <Fragment key={n}>{piece}</Fragment>;
  });
}

type Block =
  | { is: "text" | "head"; text: string }
  /** `from`: number of the first item; `inner`: it belongs to the item before it. */
  | { is: "list"; items: string[]; ordered: boolean; from: number; inner: boolean }
  | { is: "table"; rows: string[][] };

const ITEM = /^\s*(?:[-*•]|(\d+)[.)])\s+/;
const cells = (line: string) =>
  line
    .trim()
    .replace(/^\||\|$/g, "")
    .split("|")
    .map(c => c.trim());

export function blocks(text: string): Block[] {
  const all: Block[] = [];
  let fresh = true;
  for (const line of text.split("\n")) {
    const last = all.at(-1);
    if (!line.trim()) {
      fresh = true;
      continue;
    }
    const item = ITEM.exec(line);
    if (/^\s*\|.*\|\s*$/.test(line)) {
      const row = cells(line);
      // The line below the head of a table only says where it ends.
      if (last?.is === "table" && !fresh) {
        if (!row.every(c => /^:?-+:?$/.test(c))) last.rows.push(row);
      } else all.push({ is: "table", rows: [row] });
    } else if (item) {
      const rest = line.slice(item[0].length);
      const ordered = item[1] !== undefined;
      const inner = /^\s{2,}/.test(line) && last?.is === "list" && (last.inner || last.ordered !== ordered);
      if (last?.is === "list" && last.ordered === ordered && last.inner === inner) last.items.push(rest);
      else all.push({ is: "list", items: [rest], ordered, from: Number(item[1] ?? 1), inner });
    } else if (/^#{1,6}\s/.test(line)) all.push({ is: "head", text: line.replace(/^#+\s+/, "") });
    else if (last?.is === "text" && !fresh) last.text += `\n${line}`;
    else if (last?.is === "list" && !fresh) last.items[last.items.length - 1] += ` ${line.trim()}`;
    else all.push({ is: "text", text: line });
    fresh = false;
  }
  return all;
}

/** Text from a file whose lines are broken for whoever edits it: here the window breaks them. */
export function unbroken(text: string): string {
  return text.replace(/([^\n])\n(?=[^\n])(?!\s*(?:[-*•]|\d+[.)]|#{1,6}|\|)\s)[ \t]*/g, "$1 ");
}

export function Prose({ text }: { text: string }) {
  return (
    <div className="prose">
      {blocks(text).map((block, n) => {
        const key = `${n}`;
        if (block.is === "list") {
          const items = block.items.map((item, i) => <li key={`${i} ${item}`}>{inline(item)}</li>);
          const inner = block.inner ? "inner" : undefined;
          // A list goes on with its own numbers after an inner one.
          return block.ordered ? (
            <ol key={key} className={inner} start={block.from === 1 ? undefined : block.from}>
              {items}
            </ol>
          ) : (
            <ul key={key} className={inner}>
              {items}
            </ul>
          );
        }
        if (block.is === "table") {
          const [head, ...rows] = block.rows;
          return (
            <table key={key}>
              <thead>
                <tr>
                  {head?.map((c, i) => (
                    <th key={`${i} ${c}`} scope="col">
                      {inline(c)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map(row => (
                  <tr key={row.join("|")}>
                    {row.map((c, i) => (
                      <td key={`${i} ${c}`}>{inline(c)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          );
        }
        return block.is === "head" ? (
          <p key={key}>
            <strong>{inline(block.text)}</strong>
          </p>
        ) : (
          <p key={key}>{inline(block.text)}</p>
        );
      })}
    </div>
  );
}
