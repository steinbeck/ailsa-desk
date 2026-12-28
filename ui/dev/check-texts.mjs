// Checks every visible text: both languages there, same values in both, quotation marks and address right, no key defined
// twice or never used, no text written into a component. Part of `npm run check`.
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer, parseSync } from "vite";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const src = join(root, "src");
const problems = [];

// Names and units that read the same in every language.
const SAME =
  /^(HSQC|HMBC|COSY|DEPT|LSD|Surge|Ailsa-Desk|English|Deutsch|PH[01]|ppm|Hz|MHz|PDF|SVG|PNG|[A-Z][a-z]?|\d*[A-Z][a-z]?|[sdtq]{1,3})$/;
const SHOWN = new Set([
  "aria-label",
  "aria-description",
  "aria-valuetext",
  "title",
  "placeholder",
  "alt",
  "label",
  "hint",
]);

const files = readdirSync(src, { recursive: true })
  .map(f => join(src, String(f)))
  .filter(f => /\.tsx?$/.test(f) && !f.includes("generated"));

// 1. The tables.
const server = await createServer({ root, logLevel: "error", server: { middlewareMode: true, ws: false } });
const tables = readdirSync(join(src, "i18n")).filter(f => /^texts(\..+)?\.ts$/.test(f));
const { texts } = await server.ssrLoadModule("/src/i18n/texts.ts");
const placeholders = text =>
  [...text.matchAll(/\{(\w+)\}/g)]
    .map(m => m[1])
    .sort()
    .join(",");
for (const [key, entry] of Object.entries(texts)) {
  for (const [what, pair] of [[key, entry], ...(entry.one ? [[`${key} (one)`, entry.one]] : [])]) {
    const { en, de } = pair;
    if (!en?.trim() || !de?.trim()) {
      problems.push(`${what}: a language is missing`);
      continue;
    }
    // The form for one may say "1" instead of the value.
    if (placeholders(en) !== placeholders(de)) problems.push(`${what}: different values in English and German`);
    if ((en.match(/“/g) ?? []).length !== (en.match(/”/g) ?? []).length)
      problems.push(`${what}: English quotes are “…”`);
    if ((de.match(/„/g) ?? []).length !== (de.match(/“/g) ?? []).length)
      problems.push(`${what}: German quotes are „…“`);
    if (/["”]/.test(de) || /["„]/.test(en)) problems.push(`${what}: wrong kind of quotation mark`);
    if (/\bIhnen\b|\p{Ll}[,;]? (Sie|Ihre?[mnrs]?)\b/u.test(de)) problems.push(`${what}: German says "Du", not "Sie"`);
    if (/\.\.\./.test(en + de)) problems.push(`${what}: use … instead of three dots`);
    if (/[⟨⟩]/.test((en + de).replace(/\{\w+\} ⟨[^⟨|⟩]+\|[^⟨|⟩]+⟩/g, "")))
      problems.push(`${what}: words for one and for more stand right behind the number: {n} ⟨one|more⟩`);
  }
}
const owner = new Map();
for (const file of tables) {
  const text = readFileSync(join(src, "i18n", file), "utf8");
  for (const [, quoted, bare] of text.matchAll(/^ {2}(?:"([^"]+)"|(\w+)): \{/gm)) {
    const key = quoted ?? bare;
    if (owner.has(key)) problems.push(`${key}: defined in ${owner.get(key)} and in ${file}`);
    owner.set(key, file);
  }
}
await server.close();

// 2. The components.
const used = new Set();
const beginnings = new Set();
const hasWord = text =>
  /\p{L}{2,}/u.test(text) &&
  !text
    .trim()
    .split(/[\s/,:;()+–]+/)
    .filter(Boolean)
    .every(w => SAME.test(w) || !/\p{L}/u.test(w));

/** Strings an expression can turn into on the screen. */
function* strings(node) {
  if (!node) return;
  if (node.type === "Literal" && typeof node.value === "string") yield node;
  else if (node.type === "TemplateLiteral")
    for (const part of node.quasis) yield { start: part.start, value: part.value.cooked ?? "" };
  else if (node.type === "ConditionalExpression") yield* [...strings(node.consequent), ...strings(node.alternate)];
  else if (node.type === "LogicalExpression") yield* [...strings(node.left), ...strings(node.right)];
  else if (node.type === "ParenthesizedExpression" || node.type === "TSAsExpression") yield* strings(node.expression);
}

for (const file of files) {
  const code = readFileSync(file, "utf8");
  const name = relative(root, file);
  const isTable = /i18n\/texts/.test(name);
  const { program, errors } = parseSync(file, code);
  if (errors.length) problems.push(`${name}: ${errors[0].message}`);
  const report = (at, text) => {
    const line = code.slice(0, at).split("\n").length;
    problems.push(`${name}:${line}: text without translation: ${JSON.stringify(text.trim().slice(0, 60))}`);
  };
  const walk = node => {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) {
      for (const child of node) walk(child);
      return;
    }
    if (typeof node.type !== "string") return;
    if (!isTable) {
      if (node.type === "Literal" && typeof node.value === "string") used.add(node.value);
      if (node.type === "TemplateLiteral") {
        const first = node.quasis[0]?.value.cooked ?? "";
        if (node.expressions.length > 0 && first.includes(".")) beginnings.add(first);
      }
      if (node.type === "JSXText" && hasWord(node.value)) report(node.start, node.value);
      if (node.type === "JSXAttribute" && SHOWN.has(node.name?.name) && node.value) {
        const value = node.value.type === "JSXExpressionContainer" ? node.value.expression : node.value;
        for (const s of strings(value)) if (hasWord(s.value)) report(s.start, s.value);
      }
      if (node.type === "JSXElement" || node.type === "JSXFragment")
        for (const child of node.children ?? [])
          if (child.type === "JSXExpressionContainer")
            for (const s of strings(child.expression)) if (hasWord(s.value)) report(s.start, s.value);
    }
    for (const [key, child] of Object.entries(node)) if (key !== "type" && typeof child === "object") walk(child);
  };
  walk(program);
}
for (const key of Object.keys(texts)) {
  if (!used.has(key) && ![...beginnings].some(b => key.startsWith(b))) problems.push(`${key}: never used`);
}

if (problems.length) {
  console.error(problems.join("\n"));
  console.error(`${problems.length} problems with texts`);
  process.exit(1);
}
console.log(`${Object.keys(texts).length} texts in both languages, ${files.length} files without fixed texts`);
