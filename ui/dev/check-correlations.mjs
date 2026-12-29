// Development only: correlations as table and list, one choice in every spectrum, and using, holding back and rejecting with a
// reason, in all three places.   AILSA_DESK_PAGE=… node dev/check-correlations.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import { check, choose, finish, openExample, project, start } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const word = (en, de) => (locale.startsWith("de") ? de : en);
const { browser, page } = await start({ scheme, locale });
await openExample(page);
const rest = (ms = 300) => page.waitForTimeout(ms);
const shot = name => page.screenshot({ path: `${out}/links-${name}-${scheme}-${locale.slice(0, 2)}.png` });

// The case as far as its correlations, without clicks: they are what this is about.
await page.evaluate(async () => {
  const { run } = await import("/src/core/client.ts");
  const { useProject, allOf } = await import("/src/core/project.ts");
  const spectrum = label => allOf(useProject.getState().entities, "spectrum").find(s => s.label === label).id;
  await run("sample.set", { formula: "C14H18O2" });
  await run("peaks.pick", { spectrum: spectrum("13C"), min_snr: 8 });
  await run("peaks.set_role", { peaks: ["p14"], role: "impurity" });
  await run("atoms.propose", {});
  for (const label of ["COSY", "HMBC"])
    await run("links.propose", { spectrum: spectrum(label), tolerance_indirect: 0, tolerance_proton: 0 });
});
const links = async () => (await project(page, "link")).list;
const one = async id => (await links()).find(l => l.id === id);
const tab = name => page.getByRole("tab", { name, exact: true }).click();
const bar = page.locator(".link-bar");
const press = async (...keys) => {
  for (const key of keys) await page.keyboard.press(key);
  await rest();
};

// The list
await tab(word("Correlations", "Korrelationen"));
await page.getByRole("radio", { name: word("List", "Liste") }).check({ force: true });
const rows = page.locator(".link-list tbody tr");
const all = await links();
check("the list has every correlation", (await rows.count()) === all.length, `${await rows.count()} of ${all.length}`);
const kinds = await rows.locator("th").allTextContents();
const three = ["HSQC", "HMBC", "COSY"].map(k => kinds.filter(x => x === k).length);
check("HSQC, HMBC and COSY are there", Math.min(...three) > 0, three);
const signals = async () => (await rows.locator("td:nth-child(2)").allTextContents()).map(s => Number.parseFloat(s));
await page.locator('.link-list [data-column="signal"] button').click();
let shifts = await signals();
check(
  "sorted by the signal, falling as in the spectrum",
  shifts.every((v, i) => i === 0 || Number.isNaN(v) || v <= shifts[i - 1]),
);
await page.locator('.link-list [data-column="signal"] button').click();
shifts = (await signals()).filter(v => !Number.isNaN(v));
check(
  "and the other way round",
  shifts.every((v, i) => i === 0 || v >= shifts[i - 1]),
);
await page.locator('.link-list [data-column="status"] button').click();
await page.getByRole("radio", { name: /^COSY/ }).check({ force: true });
check("only COSY", (await rows.count()) === three[2]);

// With the keys: choose, reject, and write down why
await rows.first().focus();
await press("ArrowDown", "Enter");
const cosy = await page.evaluate(() => document.activeElement.dataset.link);
check(
  "the arrow goes to the next line, Enter chooses it",
  (await rows.nth(1).getAttribute("aria-selected")) === "true",
);
const before = await one(cosy);
await press("x");
check("X rejects a COSY correlation", (await one(cosy)).status === "rejected");
await bar.locator(".link-why").fill("Beside the diagonal");
await shot("list");
await press("Enter");
let now = await one(cosy);
check("a reason can be added afterwards", now.basis.en === "Beside the diagonal" && now.status === "rejected");
check("the measurement stays", (now.measured?.en ?? "") === before.basis.en, now.measured?.en);
check("both stand below the list", (await bar.innerText()).includes("Beside the diagonal"));
await rows.first().focus();
await page.locator(`[data-link="${cosy}"]`).focus();
await press("h");
now = await one(cosy);
check(
  "another state takes the old reason away and leaves the measurement",
  now.basis.en === before.basis.en && !now.measured,
);

// The table: a reason together with the change; the COSY and the HSQC in their cells
await page.getByRole("radio", { name: word("Table", "Tabelle") }).check({ force: true });
const used = all.find(l => l.kind === "hmbc" && l.status === "used" && l.a.length === 1 && l.b.length === 1);
const cell = kind => page.locator(`.grid-cell[aria-label*="${kind} "]:not([aria-label*="HMBC "])`).first();
const marked = page.locator('.grid-cell[data-lit="true"]');
await page.evaluate(async id => (await import("/src/core/selection.ts")).pick(id), used.id);
await rest();
await bar.locator(".link-why").fill("Too weak");
await bar.getByRole("button", { name: word("Hold back", "Zurückhalten") }).click();
await rest();
now = await one(used.id);
check("held back with a reason in one go", now.status === "held" && now.basis.en === "Too weak" && !!now.measured);
await shot("table");
await cell("COSY").click();
await rest();
check("a cell with only a COSY correlation can be chosen", (await bar.innerText()).includes("COSY"));
await cell("COSY").focus();
await press("x");
const struck = (await links()).filter(l => l.kind === "cosy" && l.status === "rejected").length;
check("and rejected with X", struck === 1, struck);
await page.locator('.grid-cell[data-own="true"]').first().click();
await rest();
check("so can the HSQC on the diagonal", (await bar.innerText()).includes("HSQC") && (await marked.count()) >= 1);

// In a low window the table is scrolled to what was chosen elsewhere, and not below its own heads
await page.setViewportSize({ width: 1280, height: 520 });
for (const [name, link] of [
  ["last", all.findLast(l => l.kind === "hmbc" && l.a.length === 1 && l.b.length === 1)],
  ["first", used],
]) {
  await page.evaluate(() => document.activeElement?.blur());
  await page.evaluate(async id => (await import("/src/core/selection.ts")).pick(id), link.id);
  await rest();
  const free = await page.locator('.grid-cell[tabindex="0"]').evaluate(cell => {
    const { left, right, top, bottom } = cell.getBoundingClientRect();
    const at = (x, y) => document.elementFromPoint(x, y)?.closest(".grid-cell") === cell;
    return cell.dataset.lit === "true" && at((left + right) / 2, top + 2) && at((left + right) / 2, bottom - 3);
  });
  check(`the ${name} one is in sight as a whole`, free);
}
await page.setViewportSize({ width: 1280, height: 800 });

// One choice in every spectrum
const lines = page.locator(".atom-lines path[data-lit]");
const atom = page.locator(".atom-row").nth(2).locator(".atom-main");
await atom.click();
await tab(word("Spectra", "Spektren"));
for (const name of ["1H", "13C", "DEPT-135", "HSQC", "HMBC"]) {
  await choose(page, name);
  check(`the chosen atom is marked in the ${name}`, (await lines.count()) > 0, await lines.count());
}
await page.evaluate(async id => (await import("/src/core/selection.ts")).pick(id), used.id);
for (const [name, least] of [
  ["1H", 1],
  ["13C", 2],
  ["DEPT-135", 2],
]) {
  await choose(page, name);
  check(`the chosen correlation is marked in the ${name}`, (await lines.count()) >= least, await lines.count());
}
await choose(page, "13C");
check("with the numbers of its signals", (await page.locator(".peak-label[data-lit]").count()) === 2);
await choose(page, "1H");
await shot("proton");

// In the spectrum: keys, menu, and a reason
await choose(page, "COSY");
const mark = page.locator('.peak-mark[data-status="held"]').nth(3);
await mark.click({ force: true });
await rest();
const ofPeak = async () => {
  const peak = await page.evaluate(
    async () => [...(await import("/src/core/selection.ts")).useSelection.getState().picked][0],
  );
  return (await links()).find(l => l.peak === peak);
};
await page.locator(".plot-area").first().focus();
await press("u");
check("U in the COSY uses the chosen correlation", (await ofPeak()).status === "used");
const lit = page.locator(".peak-mark[data-lit]").first();
await lit.click({ button: "right", force: true });
await page.getByRole("menuitem", { name: word("With a reason…", "Mit einem Grund…") }).click();
const here = page.locator(".judge-here");
await here.waitFor();
await here.locator(".link-why").fill("Noise of the diagonal");
await shot("spectrum");
await here.getByRole("button", { name: word("Reject", "Verwerfen") }).click();
await rest();
now = await ofPeak();
check("rejected with a reason in the spectrum", now.status === "rejected" && now.basis.en === "Noise of the diagonal");
check("the window at the peak closes", (await here.count()) === 0);
check("and it is struck out there", (await page.locator('.peak-mark[data-status="rejected"][data-lit]').count()) === 1);
await finish(browser);
