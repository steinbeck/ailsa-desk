// Development only: a folder with good, damaged and foreign files, several processed versions, a corrected experiment.
//   AILSA_DESK_PAGE=… node dev/check-import.mjs <folder for pictures> [folder with real data]
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { check, finish, project, start } from "./operate.mjs";

const out = process.argv[2] ?? ".";
const more = process.argv[3];
const samples = resolve("../crates/spectro-io/tests/data");
const folder = join(mkdtempSync(join(tmpdir(), "ailsa-desk-")), "Messung Größe");
mkdirSync(folder);
copyFileSync(join(samples, "jcamp/infrared/ir.dx"), join(folder, "good.dx"));
const whole = readFileSync(join(samples, "mzml/made-up-plain/plain.mzML"));
writeFileSync(join(folder, "cut.mzML"), whole.subarray(0, whole.length / 9));
writeFileSync(join(folder, "empty.jdf"), "");
writeFileSync(join(folder, "result.mnova"), "Mestrelab Research S.L. and some more bytes");

const { browser, page } = await start();
const rest = (ms = 400) => page.waitForTimeout(ms);
const open = path =>
  page.evaluate(async path => {
    const { openPaths } = await import("/src/core/actions.ts");
    await openPaths([path]);
  }, path);
// A foreign file alone, on the start screen: the explanation names the way out
await open(join(folder, "result.mnova"));
await rest();
const said = await page.locator('[role="alert"]').first().textContent();
check("a file of Mnova is explained", said.includes("Mnova") && said.includes("File > Save As"), said.slice(0, 90));
await page.screenshot({ path: `${out}/mnova.png` });

await open(folder);
await page.waitForSelector(".chip");
await rest();
check(
  "the good spectrum is open",
  (await project(page, "spectrum")).list.some(s => s.path.includes("good.dx")),
);
await page.locator(".not-read").click();
await page.waitForSelector(".not-read-list");
const list = await page.locator(".not-read-list").innerText();
check(
  "every file that was not read is named with a reason",
  ["empty.jdf", "result.mnova", "File > Save As"].every(w => list.includes(w)),
);
await page.screenshot({ path: `${out}/not-read.png` });
await page.keyboard.press("Escape");

if (more) {
  // Two processed versions of the same measurement
  const own = mkdtempSync(join(tmpdir(), "ailsa-desk-"));
  const from = join(more, "bruker-caffeine-drx700/1");
  if (existsSync(from)) {
    cpSync(from, join(own, "1"), { recursive: true });
    cpSync(join(from, "pdata/1"), join(own, "1/pdata/7"), { recursive: true });
    await open(own);
    await rest(900);
    const two = (await project(page, "spectrum")).list.at(-1);
    await page.locator(".chip", { hasText: two.label }).last().click();
    await rest(600);
    await page.locator(".plot-head .choose-button").click();
    await page.screenshot({ path: `${out}/versions.png` });
    await page.getByRole("option", { name: "pdata/7" }).click();
    await rest(600);
    const now = (await project(page, "spectrum")).list.find(s => s.id === two.id);
    check(
      "one of two processed versions can be chosen",
      now.versions[now.shown].part === "pdata/7",
      now.versions.map(v => v.part).join(),
    );
  }
  // Recorded with gaps: named, and nothing wrong is drawn
  const gaps = join(more, "bruker-nus-citronellol-raw/21");
  if (existsSync(gaps)) {
    await open(gaps);
    await rest(900);
    const nus = (await project(page, "spectrum")).list.at(-1);
    await page.locator(".chip", { hasText: nus.label }).last().click();
    await rest(500);
    check(
      "data with gaps are named as such",
      nus.non_uniform && /NUS/.test(await page.locator(".plot-frame").innerText()),
    );
    await page.screenshot({ path: `${out}/nus.png` });
  }
}
await finish(browser);
