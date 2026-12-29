// Development and CI: goes through the tour as a person would, by doing what each step says. One picture per step.
//
//   node dev/tour.mjs [<folder for pictures>] [--keyboard]     AILSA_DESK_PAGE says where the page is
import { chromium } from "@playwright/test";

const args = process.argv.slice(2);
const keyboard = args.includes("--keyboard");
const out = args.find(a => !a.startsWith("--"));
const [width, height] = (process.env.AILSA_DESK_SIZE ?? "1280x800").split("x").map(Number);
const browser = await chromium.launch({ args: ["--ignore-gpu-blocklist", "--enable-unsafe-swiftshader"] });
const page = await browser.newPage({ viewport: { width, height }, locale: process.env.AILSA_DESK_LOCALE ?? "en-GB" });
const problems = [];
page.on("console", m => m.type() === "error" && problems.push(m.text()));
page.on("pageerror", e => problems.push(String(e)));
await page.goto(process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/");

const isMac = await page.evaluate(() => navigator.userAgent.includes("Mac"));
const mod = isMac ? "Meta" : "Control";

/** Reaches something with Tab and arrow keys only, as somebody without a mouse does; or simply clicks it. */
async function use(locator, press = "Enter") {
  await locator.waitFor({ state: "attached", timeout: 15000 });
  if (!keyboard) return locator.click(press === "add" ? { modifiers: [mod] } : {});
  const here = () => locator.evaluate(e => e === document.activeElement);
  const arrows = await locator.evaluate(e =>
    e.getAttribute("role") === "tab" ? "ArrowRight" : e.getAttribute("role") === "gridcell" ? "grid" : null,
  );
  for (let i = 0; i < 260 && !(await here()); i++) {
    const role = await page.evaluate(() => document.activeElement?.getAttribute("role"));
    if (arrows === "ArrowRight" && role === "tab") await page.keyboard.press("ArrowRight");
    else if (arrows === "grid" && role === "gridcell") {
      const [r, c] = await locator.evaluate(e => e.dataset.cell.split(" ").map(Number));
      const [r0, c0] = await page.evaluate(() => document.activeElement.dataset.cell.split(" ").map(Number));
      await page.keyboard.press(r > r0 ? "ArrowDown" : r < r0 ? "ArrowUp" : c > c0 ? "ArrowRight" : "ArrowLeft");
    } else await page.keyboard.press("Tab");
  }
  if (!(await here())) throw new Error(`not reached with the keyboard: ${locator}`);
  const seen = await locator.evaluate(e => {
    const style = getComputedStyle(e);
    return style.outlineStyle !== "none" && Number.parseFloat(style.outlineWidth) >= 2;
  });
  if (!seen) problems.push(`focus not visible on ${locator}`);
  await page.keyboard.press(press === "add" ? `${mod}+Enter` : press);
}

const guide = name => page.locator(".guide").getByRole("button", { name });
const link = name => page.locator(".link-actions").getByRole("button", { name });
const cell = name => page.getByRole("gridcell", { name });
const atom = shift => page.locator(".atom-main", { hasText: shift }).first();
const structures = async n =>
  page.waitForFunction(
    ([n]) => document.querySelector(".remains-number")?.textContent.replace(/\D/g, "") === (n === 0 ? "" : String(n)),
    [n],
    { timeout: 20000 },
  );

const steps = [
  [
    "formula",
    async () => {
      await use(page.locator(".formula"), "End");
      await page.keyboard.type("C14H18O2");
      await page.keyboard.press("Enter");
    },
  ],
  ["pick", () => use(guide(/Pick above|auswählen/))],
  [
    "impurity",
    async () => {
      await use(guide(/Look at them|Ansehen/));
      await use(guide(/is impurity|ist Verunreinigung/));
    },
  ],
  ["atoms", () => use(guide(/Propose atoms|Atome vor/))],
  ["cosy", () => use(guide(/COSY/))],
  [
    "hmbc",
    async () => {
      await use(guide(/HMBC/));
      await structures(7);
    },
  ],
  [
    "carbonyl",
    async () => {
      await use(guide(/O1/));
      await structures(6);
    },
  ],
  [
    "oxygen",
    async () => {
      for (const shift of ["142.80", "163.11"]) {
        await use(atom(shift));
        await use(page.locator(".atom-main", { hasText: "O2" }).last(), "add");
        await use(page.locator(".bond-bar .button"));
      }
      await structures(2);
    },
  ],
  ["compare", () => use(page.getByRole("tab", { name: /Compare|Vergleich/ }))],
  [
    "trap",
    async () => {
      await use(page.getByRole("tab", { name: /Correlations|Korrelationen/ }));
      await use(cell(/^107\.20 \/ 2\.85, 2\.67/));
      await use(link(/^(Use|Verwenden)$/));
      await structures(1);
    },
  ],
  [
    "undo",
    async () => {
      if (keyboard) await page.keyboard.press(`${mod}+z`);
      else await page.getByRole("button", { name: /^(Undo|Rückgängig)$/ }).click();
      await structures(2);
    },
  ],
  [
    "methyl",
    async () => {
      await use(cell(/^163\.11 \/ 0\.93/));
      await use(link(/^(Use|Verwenden)$/));
      await structures(0);
    },
  ],
  [
    "four",
    async () => {
      await use(link(/four bonds|Vier Bindungen/));
      await structures(1);
    },
  ],
  ["doubts", () => use(page.getByRole("tab", { name: /Doubts|Zweifel/ }))],
  ["end", async () => {}],
];

const started = Date.now();
await use(page.getByRole("button", { name: /Try the example|Beispiel ausprobieren|From the beginning|Von vorn/ }));
await page.waitForSelector(".tour");
await page.waitForSelector(".chip");
let n = 0;
for (const [name, perform] of steps) {
  const shot = part =>
    out && page.screenshot({ path: `${out}/tour-${String(n).padStart(2, "0")}-${name}-${part}.png` });
  n++;
  await page.waitForFunction(
    n => /\d+/.exec(document.querySelector(".tour-about p")?.textContent ?? "")?.[0] === String(n),
    n,
  );
  await page.waitForTimeout(350);
  await shot("a");
  await perform();
  const next = page.locator(".tour-ways .button").last();
  await page
    .waitForFunction(
      () => !document.querySelector(".tour-ways .button:last-child")?.hasAttribute("data-disabled"),
      null,
      {
        timeout: 20000,
      },
    )
    .catch(() => problems.push(`${name}: the tour does not notice that the step is done`));
  await page.waitForTimeout(name === "end" ? 0 : 400);
  await shot("b");
  console.log(`${name}: ${(await page.locator(".tour-do p span").first().textContent()).slice(0, 150)}`);
  await use(next);
}
await page.waitForSelector(".tour", { state: "detached" });
// Without the chemistry part the structures are counted but not shown.
const first = (await page.locator(".candidate").count())
  ? await page.locator(".candidate").first().textContent()
  : "no shifts";
console.log(
  `${keyboard ? "keyboard only" : "mouse"}, ${width} x ${height}, ${Math.round((Date.now() - started) / 1000)} s; ${first}`,
);
await browser.close();
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
