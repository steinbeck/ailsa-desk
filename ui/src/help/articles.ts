/**
 * The help articles: Markdown files in `docs/help/<language>/`, the same names in both languages, built into the app so that
 * they are there without a network. The web page uses the same files.
 */
import { rank } from "../around/findText";
import type { Language } from "../i18n";
import { anchor, type Block, parse } from "./markdown";

export interface Article {
  /** Name of the file without its ending. */
  name: string;
  title: string;
  order: number;
  /** Parts of the window it explains: values of `data-help`. */
  places: string[];
  /** Other words to find it by. */
  words: string[];
  blocks: Block[];
  /** Everything as plain text, for searching. */
  text: string;
}

export interface Term {
  term: string;
  id: string;
  text: string;
}

const files = import.meta.glob<string>("../../../docs/help/*/*.md", { query: "?raw", import: "default", eager: true });

function read(path: string, source: string): [string, Article] | null {
  const place = /help\/(\w+)\/([\w-]+)\.md$/.exec(path);
  const parts = /^---\n(.*?)\n---\n(.*)$/s.exec(source.replace(/\r\n/g, "\n"));
  if (!place || !parts) return null;
  const head = Object.fromEntries(
    (parts[1] ?? "").split("\n").map(line => {
      const at = line.indexOf(":");
      return [line.slice(0, at).trim(), line.slice(at + 1).trim()];
    }),
  );
  const several = (value: string | undefined) => (value ? value.split(",").map(v => v.trim()) : []);
  const body = parts[2] ?? "";
  return [
    place[1] ?? "en",
    {
      name: place[2] ?? "",
      title: head["title"] ?? "",
      order: Number(head["order"] ?? 99),
      places: several(head["places"]),
      words: several(head["words"]),
      blocks: parse(body),
      text: body.replace(/[*`#|]/g, " "),
    },
  ];
}

const all: Record<string, Article[]> = {};
for (const [path, source] of Object.entries(files)) {
  const found = read(path, source);
  if (found) all[found[0]] = [...(all[found[0]] ?? []), found[1]].sort((a, b) => a.order - b.order);
}

export const articles = (language: Language): readonly Article[] => all[language] ?? [];
export const article = (language: Language, name: string) => articles(language).find(a => a.name === name);
export const articleFor = (language: Language, place: string) =>
  articles(language).find(a => a.places.includes(place)) ?? articles(language)[0];

/** The glossary is an article whose headings are the terms. */
export function terms(language: Language): Term[] {
  const blocks = article(language, "glossary")?.blocks ?? [];
  const list: Term[] = [];
  for (const b of blocks) {
    if (b.is === "heading") list.push({ term: b.text, id: anchor(b.text), text: "" });
    else if (b.is === "text" && list.length > 0) (list.at(-1) as Term).text += `${b.text} `;
  }
  return list;
}

export function find(language: Language, query: string): { terms: Term[]; articles: Article[] } {
  return {
    terms: rank(query, terms(language), t => [t.term]).slice(0, 5),
    articles: rank(
      query,
      articles(language).filter(a => a.name !== "glossary"),
      a => [a.title, ...a.words, a.text],
    ),
  };
}
