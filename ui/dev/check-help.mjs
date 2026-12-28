// Checks the help articles: the same files, links and anchors in both languages, and every link leads somewhere.
// Part of `npm run check`.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "docs", "help");
const src = join(root, "..", "..", "ui", "src");
const languages = ["en", "de"];
const problems = [];
const anchor = text =>
  text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .replace(/^-|-$/g, "");

const actions = new Set();
for (const file of readdirSync(src, { recursive: true })
  .map(String)
  .filter(f => /\.tsx?$/.test(f) && !f.includes("generated"))) {
  for (const [, id] of readFileSync(join(src, file), "utf8").matchAll(/^\s+id: "([\w.]+)",$/gm)) actions.add(id);
}

const articles = {};
for (const language of languages) {
  articles[language] = {};
  for (const file of readdirSync(join(root, language)).filter(f => f.endsWith(".md"))) {
    const source = readFileSync(join(root, language, file), "utf8");
    const parts = /^---\n(.*?)\n---\n(.*)$/s.exec(source);
    const where = `docs/help/${language}/${file}`;
    if (!parts) {
      problems.push(`${where}: no head with title, order, places and words`);
      continue;
    }
    const head = Object.fromEntries(
      parts[1].split("\n").map(l => [l.slice(0, l.indexOf(":")), l.slice(l.indexOf(":") + 1).trim()]),
    );
    if (!head.title || !Number(head.order)) problems.push(`${where}: title or order is missing`);
    if (
      language === "de" &&
      /\bIhnen\b|\p{Ll}[,;]? (Sie|Ihre?[mnrs]?)\b/u.test(parts[2].replace(/\b(sieh|dass|weil|wenn) sie\b/gi, ""))
    )
      problems.push(`${where}: German says "Du", not "Sie"`);
    articles[language][file] = {
      head,
      headings: [...parts[2].matchAll(/^#{1,4} (.+)$/gm)].map(m => anchor(m[1])),
      links: [...parts[2].matchAll(/\]\((.+?)\)/g)].map(m => m[1]),
    };
  }
}
for (const language of languages) {
  const other = languages.find(l => l !== language);
  for (const [file, a] of Object.entries(articles[language])) {
    const where = `docs/help/${language}/${file}`;
    const twin = articles[other][file];
    if (!twin) problems.push(`${where}: missing in ${other}`);
    else {
      for (const what of ["order", "places"])
        if (twin.head[what] !== a.head[what]) problems.push(`${where}: other ${what} than in ${other}`);
      if (file !== "glossary.md" && twin.headings.length !== a.headings.length)
        problems.push(`${where}: other number of headings than in ${other}`);
      if (file === "glossary.md" && twin.headings.length !== a.headings.length)
        problems.push(`${where}: other number of terms than in ${other}`);
    }
    for (const to of a.links) {
      if (to.startsWith("https://")) continue;
      if (to.startsWith("action:")) {
        if (!actions.has(to.slice(7))) problems.push(`${where}: there is no action ${to.slice(7)}`);
        continue;
      }
      const [target, id] = to.split("#");
      const goal = articles[language][target || file];
      if (!goal) problems.push(`${where}: link to ${to} leads nowhere`);
      else if (id && !goal.headings.includes(id)) problems.push(`${where}: ${target} has no heading ${id}`);
    }
  }
}
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`${Object.keys(articles.en).length} help articles in both languages, all links lead somewhere`);
