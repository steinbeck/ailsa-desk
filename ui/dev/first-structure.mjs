// Follows docs/first-structure.md and its German twin to the letter: presses what the page says to press, types what it says to
// type, and wants every word in bold on the screen at that moment. What stands under "If not" has to exist in the app.
//   AILSA_DESK_PAGE=… node dev/first-structure.mjs en|de
import { readdirSync, readFileSync } from "node:fs";
import { chromium } from "@playwright/test";
import { DRAWING } from "./operate.mjs";

const address = process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/";
const texts = readdirSync("src/i18n")
  .map(f => readFileSync(`src/i18n/${f}`, "utf8"))
  .join("\n");
// "press **A**", "press the cross at its right end (**A**)", and the first column of the table of buttons.
const PRESS = /(?:(?<!\p{L})(?:press|open|drücke|öffne)(?!\p{L})[^.*:\n]*?\(?|^\| )\*\*([^*]+)\*\*/gimu;
const IF_NOT = /^- \*\*(If not|Wenn nicht):\*\*[\s\S]*?(?=\n\n|\n- |$)/gm;
const LEADS = /^- \*\*(You see|Du siehst|If not|Wenn nicht):\*\*/gm;
/** What the page says to press where the example was opened before. */
const AGAIN = { "Try the example": "From the beginning", "Beispiel ausprobieren": "Von vorn" };
const bold = text => [...text.matchAll(/\*\*([^*]+)\*\*/g)].map(m => m[1].replace(/\s+/g, " "));
let failed = 0;

const german = process.argv[2] === "de";
const [file, locale] = german ? ["../docs/first-structure.de.md", "de-DE"] : ["../docs/first-structure.md", "en-GB"];
const browser = await chromium.launch({ args: DRAWING });
const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, locale });
await page.goto(address);
await page.waitForSelector(".start");
const screen = () =>
  page.evaluate(() =>
    [
      // biome-ignore lint/performance/useDomNodeTextContent: only what is really shown counts
      document.body.innerText,
      ...[...document.querySelectorAll("[aria-label]")].map(e => e.getAttribute("aria-label")),
    ]
      .join(" ")
      .replace(/\s+/g, " "),
  );
/** Within 20 seconds; a search or a prediction may still be running. */
const there = async words => {
  for (let i = 0; i < 80; i++) {
    if ((await screen()).includes(words)) return true;
    await page.waitForTimeout(250);
  }
  return false;
};
const say = (fine, what) => {
  if (!fine) failed++;
  console.log(`${fine ? "ok    " : "FAILED"} ${locale} ${what}`);
};
for (const section of readFileSync(file, "utf8").split(/^## /m).slice(1)) {
  const [title = ""] = section.split("\n");
  if (!/^\d/.test(title)) continue;
  const otherwise = [...section.matchAll(IF_NOT)].map(m => m[0]).join("\n");
  const main = section.replace(IF_NOT, "").replace(LEADS, "- ");
  const presses = new Set([...main.matchAll(PRESS)].map(m => m[1].replace(/\s+/g, " ")));
  const typed = /`([^`]+)`/.exec(main)?.[1];
  if (typed) {
    await page.locator(".formula").fill(typed);
    await page.keyboard.press("Enter");
  }
  for (let words of bold(main)) {
    if (AGAIN[words] && !(await screen()).includes(words)) {
      presses.add(AGAIN[words]);
      words = AGAIN[words];
    }
    const found = await there(words);
    say(found, `${title}: “${words}”${presses.has(words) ? ", pressed" : ""}`);
    if (!presses.delete(words)) continue;
    // Without this press nothing below can be right.
    if (!found) process.exit(1);
    // The page says where: the line at the top comes before a button of the same name elsewhere.
    const named = where =>
      where.getByRole("button", { name: words, exact: true }).or(where.getByRole("tab", { name: words, exact: true }));
    const inLine = named(page.locator(".guide"));
    await ((await inLine.count()) > 0 ? inLine : named(page)).first().click();
    await page.waitForTimeout(600);
  }
  for (const words of bold(otherwise.replace(LEADS, "")))
    say(texts.includes(`"${words}`) || (await screen()).includes(words), `${title}, if not: “${words}”`);
}
await browser.close();
console.log(failed ? `${failed} failed` : "the page can be followed to the letter");
process.exit(failed ? 1 : 0);
