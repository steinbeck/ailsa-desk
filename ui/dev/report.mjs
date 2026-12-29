// Development only: the report of the solved example, operated with clicks: every statement is followed to its measurement,
// the text for journals is read, and pictures are taken.
//   AILSA_DESK_PAGE=… node dev/report.mjs <folder> [en-GB|de-DE] [light|dark]
import { check, finish, start } from "./operate.mjs";

const [out, locale = "en-GB", scheme = "light"] = process.argv.slice(2);
const german = locale.startsWith("de");
const say = (en, de) => (german ? de : en);
const { browser, page } = await start({ scheme, locale, ratio: 2 });
const shot = name => page.screenshot({ path: `${out}/${name}-${german ? "de" : "en"}-${scheme}.png` });
const rest = ms => page.waitForTimeout(ms);

// The case, through the same requests the interface sends.
await page.waitForSelector(".start");
await page.evaluate(async () => {
  const { request, run } = await import("/src/core/client.ts");
  const { useProject, allOf } = await import("/src/core/project.ts");
  const all = kind => allOf(useProject.getState().entities, kind);
  // The answer to a request may be there before the news of what it changed.
  const until = async fine => {
    while (!fine()) await new Promise(next => setTimeout(next, 20));
  };
  const did = async (...command) => {
    const { step } = await run(...command);
    await until(() => (useProject.getState().steps.at(-1)?.step ?? 0) >= step);
  };
  await request("project.new");
  await request("example.open");
  await until(() => all("spectrum").length === 6);
  await did("sample.set", { formula: "C14H18O2" });
  const spectrum = kind => all("spectrum").find(s => s.kind === kind).id;
  await did("peaks.pick", { spectrum: spectrum("carbon"), min_snr: 8 });
  const foreign = all("peak").filter(p => Math.abs(p.at[0] - 29.71) < 0.05);
  await did("peaks.set_role", { peaks: foreign.map(p => p.id), role: "impurity" });
  await did("atoms.propose", {});
  for (const kind of ["cosy", "hmbc"])
    await did("links.propose", { spectrum: spectrum(kind), tolerance_indirect: 0, tolerance_proton: 0 });
  const [carbonyl, oxygen] = [all("atom").find(a => a.shift > 199), all("atom").find(a => a.element === "O")];
  await did("bonds.add", { a: carbonyl.id, b: oxygen.id }, "199.95 ppm is typical of C=O");
});
await page.waitForSelector(".candidate", { timeout: 30000 });
await page.getByRole("tab", { name: say("Report", "Bericht"), exact: true }).click();
await page.waitForSelector(".report .structure");
await rest(700);
await shot("report-1");

const claim = text => page.locator(".report .claim").filter({ hasText: text }).first();
await claim(/0\.93 \/ 163\.11/).click();
await page.waitForSelector(".evidence img");
await rest(300);
await shot("report-2-evidence");
await page.locator(".report").getByRole("rowheader", { name: "HMBC" }).first().scrollIntoViewIfNeeded();
await shot("report-3-tables");

// What the app chose by itself has to be told from what somebody decided.
const inputs = page
  .locator(".report-part")
  .filter({ has: page.getByRole("heading", { name: say("What went into the search", "Was in die Suche einging") }) });
await inputs.scrollIntoViewIfNeeded();
await inputs.getByRole("heading").evaluate(e => e.scrollIntoView({ block: "start" }));
await rest(300);
const told = await inputs.innerText();
check(
  "the choices of the app are told",
  new RegExp(say("The app read \\d+ HMBC and COSY", "Die App hat \\d+ HMBC- und COSY")).test(told),
);
check("the bond entered by hand is told", new RegExp(say("Bond between C1", "Bindung zwischen C1")).test(told));
await shot("report-9-inputs");

// From every statement and row to the measurement and to what the engine was given.
const seen = { followed: 0, pictures: 0, engine: 0 };
for (const button of await page.locator(".report .claim, .report-table tbody th button").all()) {
  if (!(await button.isVisible())) continue;
  await button.click();
  const evidence = page.locator(".evidence");
  const picture = await evidence
    .locator("img")
    .first()
    .waitFor({ timeout: 1200 })
    .then(() => true)
    .catch(() => false);
  if ((await evidence.locator(".evidence-card").count()) === 0) {
    check("evidence for each statement", false, await button.textContent());
    continue;
  }
  seen.followed++;
  seen.pictures += picture ? 1 : 0;
  seen.engine += (await evidence.locator("code, pre").count()) > 0 ? 1 : 0;
}
check("at least ten statements lead to a measured peak", seen.pictures >= 10, `${seen.pictures} of ${seen.followed}`);
check("at least ten statements lead to the input of the engine", seen.engine >= 10, `${seen.engine}`);

await claim(/199\.95.*O1|O1.*199\.95/).click();
await rest(400);
await shot("report-4-bond");
await claim(/0\.93 \/ 163\.11/).click();
await page.getByRole("button", { name: say("Show in HMBC", "In HMBC zeigen") }).click();
await rest(1200);
await shot("report-5-spectrum");
check(
  "the spectrum is on the stage",
  await page.getByRole("tab", { name: say("Spectra", "Spektren"), exact: true, selected: true }).isVisible(),
);
await page.getByRole("tab", { name: say("Report", "Bericht"), exact: true }).click();
await page.waitForSelector(".report .structure");
await page.getByRole("button", { name: say("Text for a journal…", "Text für eine Zeitschrift…") }).click();
await page.waitForSelector(".journal p");
await rest(300);
const text = await page.locator(".journal").innerText();
check("text for ACS", text.includes("13C{1H} NMR (CDCl3, 75 MHz)"), text.slice(0, 60));
await shot("report-6-journal");
await page.getByRole("tab", { name: "J. Nat. Prod." }).click();
await page.waitForSelector(".journal table");
await rest(300);
await shot("report-7-table");
await page.keyboard.press("Escape");
await page.getByRole("button", { name: say("Save…", "Sichern…"), exact: true }).click();
await rest(300);
await shot("report-8-menu");
await page.keyboard.press("Escape");

// Somebody concludes and goes on working. Text and files keep to the conclusion, and the window says so.
await page.evaluate(async () => {
  const { run } = await import("/src/core/client.ts");
  const { useProject, allOf } = await import("/src/core/project.ts");
  const all = kind => allOf(useProject.getState().entities, kind);
  const until = async fine => {
    while (!fine()) await new Promise(next => setTimeout(next, 50));
  };
  await run("search.start", {});
  await until(() => all("run").some(r => r.state === "done"));
  await run("conclusion.declare", { kind: "undecided", key: null, support: [], open: [] });
  await until(() => all("outcome").length > 0);
  const used = all("link").find(l => l.kind === "hmbc" && l.status === "used");
  await run("links.set", { links: [used.id], status: "rejected" });
});
const later = say("Entries were changed after the conclusion", "Nach dem Schluss wurden Einträge geändert");
await page.getByRole("button", { name: say("Text for a journal…", "Text für eine Zeitschrift…") }).click();
await page.waitForSelector(".journal-notes li");
await rest(300);
check("the text says that there are later entries", (await page.locator(".journal-notes").innerText()).includes(later));
await shot("report-10-later-text");
await page.keyboard.press("Escape");
page.once("dialog", dialog => dialog.accept(`${out}/shifts-${german ? "de" : "en"}-${scheme}.csv`));
await page.getByRole("button", { name: say("Save…", "Sichern…"), exact: true }).click();
await page.getByRole("menuitem", { name: say("Table of shifts", "Tabelle der Verschiebungen") }).click();
const message = page.getByText(later).last();
await message.waitFor({ timeout: 5000 });
check("saving says it as well", await message.isVisible());
await shot("report-11-later-saved");
await finish(browser);
