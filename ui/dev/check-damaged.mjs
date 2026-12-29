// Development only: a project put together from a damaged file that lost the files of one spectrum. The message about it covers
// nothing, can be put aside and found again; the spectrum says what is lost and what helps. The core has to run on this
// computer.   AILSA_DESK_PAGE=… node dev/check-damaged.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { check, choose, finish, openExample, project, start, until } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const word = (en, de) => (locale.startsWith("de") ? de : en);
const { browser, page } = await start({ scheme, locale });
await openExample(page);
const shot = name => page.screenshot({ path: `${out}/damaged-${name}-${scheme}-${locale.slice(0, 2)}.png` });
const ask = (method, params) =>
  page.evaluate(async ([m, p]) => (await import("/src/core/client.ts")).request(m, p), [method, params]);
/** Whether a click in the middle of it arrives there. */
const reached = async at =>
  at
    .click({ trial: true, timeout: 2000 })
    .then(() => true)
    .catch(() => false);
const tab = name => page.getByRole("tab", { name, exact: true }).click();

await page.evaluate(async () => {
  const { run } = await import("/src/core/client.ts");
  const { useProject, allOf } = await import("/src/core/project.ts");
  const spectrum = label => allOf(useProject.getState().entities, "spectrum").find(s => s.label === label).id;
  await run("sample.set", { formula: "C14H18O2" });
  await run("peaks.pick", { spectrum: spectrum("13C"), min_snr: 8 });
  await run("peaks.set_role", { peaks: ["p14"], role: "impurity" });
  await run("atoms.propose", {});
  await run("links.propose", { spectrum: spectrum("HMBC"), tolerance_indirect: 0, tolerance_proton: 0 });
});

// The files of the 13C spectrum are taken out, and the first page is overwritten.
const file = join(mkdtempSync(join(tmpdir(), "damaged-")), "case.ailsadesk");
await ask("project.save_as", { path: file });
const carbon = (await project(page, "spectrum")).list.find(s => s.label === "13C");
const source = (await project(page, "source")).list.find(s => s.id === carbon.source);
await ask("project.close", null);
const db = new DatabaseSync(file);
const lost = source.files.filter(f => f.path.startsWith(`${carbon.path}/`));
for (const f of lost) db.prepare("DELETE FROM files WHERE sha256 = ?").run(f.sha256);
db.exec("VACUUM");
db.close();
const bytes = readFileSync(file);
bytes.fill(0xa5, 0, 4096);
writeFileSync(file, bytes);
await ask("project.open", { path: file });

// The message, and the buttons below the table
const message = page.getByRole("alert").filter({ hasText: word("damaged file", "beschädigten Datei") });
await message.waitFor();
await tab(word("Correlations", "Korrelationen"));
await page.getByRole("gridcell", { name: /163\.11 \/ 0\.93/ }).click();
const bar = page.locator(".link-actions");
await bar.waitFor();
// With a reason all three are ready, whatever state the correlation is in.
await bar.locator(".link-why").fill("x");
for (const [width, height] of [
  [1280, 800],
  [900, 700],
]) {
  await page.setViewportSize({ width, height });
  await page.waitForTimeout(300);
  await shot(`links-${width}`);
  const covered = await page.evaluate(() => {
    const over = document.querySelector('[role="alert"]').getBoundingClientRect();
    const parts = [...document.querySelectorAll("button, .side, .stage")].filter(e => !e.closest('[role="alert"]'));
    return parts
      .filter(e => e.getClientRects().length > 0)
      .filter(e => {
        const box = e.getBoundingClientRect();
        return (
          Math.min(box.right, over.right) - Math.max(box.left, over.left) > 1 &&
          Math.min(box.bottom, over.bottom) - Math.max(box.top, over.top) > 1
        );
      })
      .map(e => e.getAttribute("aria-label") ?? (e.textContent.slice(0, 20) || e.className));
  });
  check(`${width}: the message covers nothing`, covered.length === 0, covered.slice(0, 6).join(" | "));
  for (const name of [word("Use", "Verwenden"), word("Hold back", "Zurückhalten"), word("Reject", "Verwerfen")])
    check(`${width}: “${name}” can be clicked`, await reached(bar.getByText(name, { exact: true })));
}
await page.setViewportSize({ width: 1280, height: 800 });
await message
  .getByRole("button", { name: word("Close", "Schließen") })
  .click({ timeout: 2000 })
  .catch(() => {});
check("it can be put aside", (await message.count()) === 0);
await shot("aside");
await page.setViewportSize({ width: 900, height: 700 });
await page.waitForTimeout(300);
await shot("aside-900");
await page.setViewportSize({ width: 1280, height: 800 });
const back = page.locator(".head").getByRole("button", { name: word("Damaged file", "Beschädigte Datei") });
await back.click({ timeout: 2000 }).catch(() => {});
check("and found again in the bar", (await message.count()) === 1);

// The spectrum without its files, and another one from the same source
await tab(word("Spectra", "Spektren"));
await page.locator(".chip", { hasText: /^13C$/ }).click();
const reason = page.locator(".stage").getByText(word("Open the original again", "Öffne das Original noch einmal"));
await reason.waitFor({ timeout: 5000 }).catch(() => {});
check("the spectrum says what is lost and what helps", (await reason.count()) === 1);
check("and speaks of no change", (await page.locator(".stage").innerText()).search(/change was|Änderung ließ/) < 0);
await shot("spectrum");
await choose(page, "HMBC");
check("the others are there", true);

// What it advises
await page.locator(".chip", { hasText: /^13C$/ }).click();
await reason.waitFor();
await page.evaluate(async () => (await import("/src/core/client.ts")).request("example.open", null).catch(() => null));
await until(
  page,
  async n => {
    const { useProject, allOf } = await import("/src/core/project.ts");
    return allOf(useProject.getState().entities, "spectrum").length > n;
  },
  6,
);
await choose(page, "13C");
check("with the original taken in again it is back", (await reason.count()) === 0);
await shot("back");

// With a name of its own the project is an ordinary one.
await ask("project.save_as", { path: `${file}-mended.ailsadesk` });
await page.waitForTimeout(500);
check("with a name of its own the message is gone", (await message.count()) + (await back.count()) === 0);
await finish(browser);
