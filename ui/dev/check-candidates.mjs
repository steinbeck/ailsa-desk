// Development only: two tautomers with one InChIKey, each picked, judged and concluded on; and searches that end in different
// ways, with the time they take on show.
//   AILSA_DESK_PAGE=… node dev/check-candidates.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import { check, command, finish, project, searched, start, until, workedExample } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const word = (en, de) => (locale.startsWith("de") ? de : en);
const { browser, page } = await start({ scheme, locale, ratio: 2 });
const shot = async name => {
  await page.waitForTimeout(250);
  await page.screenshot({ path: `${out}/candidates-${name}-${scheme}-${locale.slice(0, 2)}.png` });
};
const button = (name, within = page) => within.getByRole("button", { name, exact: true });
const tab = name => page.getByRole("tab", { name }).click();
const request = (method, params) =>
  page.evaluate(
    async ([method, params]) => (await import("/src/core/client.ts")).request(method, params),
    [method, params],
  );

// 2-Pyridone and 2-hydroxypyridine: the ring is given, open is only where the hydrogen sits.
const OXO = "O=c1cccc[nH]1";
const HYDROXY = "Oc1ccccn1";
await page.locator(".start").waitFor();
await request("project.new");
await command(page, "sample.set", { formula: "C5H5NO" });
const atom = async (element, shift, hydrogens, hybrid) =>
  (await command(page, "atoms.add", { element, shift, hydrogens, hybrid, proton_shifts: [], peak: null }))[0];
const ring = [];
for (const [shift, h] of [
  [165.0, 0],
  [120.4, 1],
  [141.6, 1],
  [106.7, 1],
  [135.2, 1],
])
  ring.push(await atom("C", shift, [h], ["sp2"]));
const n = await atom("N", null, [0, 1], ["sp2", "sp3"]);
const o = await atom("O", null, [0, 1], ["sp2", "sp3"]);
for (const [a, b] of [...ring.slice(1).map((c, i) => [ring[i], c]), [ring[4], n], [n, ring[0]], [ring[0], o]])
  await command(page, "bonds.add", { a, b });
await searched(page);
const { items } = await request("candidates", { most: 10, run: null });
check(
  "two tautomers, one InChIKey",
  items.length === 2 && items[0].key === items[1].key,
  items.map(c => c.smiles).join(),
);
check(
  "they are the two that are meant",
  items.every(c => [OXO, HYDROXY].includes(c.smiles)),
);

const candidate = i => page.locator(".candidate").nth(i);
await candidate(1)
  .getByRole("button", { name: word("Compare", "Vergleichen") })
  .click();
check("one press picks one of them", (await page.locator(".candidate[data-chosen]").count()) === 1);
await tab(word("Compare", "Vergleich"));
const figures = page.locator(".compare-structures figure");
check("and that one is shown", (await figures.count()) === 1);
await candidate(0)
  .getByRole("button", { name: word("Compare", "Vergleichen") })
  .click();
await until(page, () => document.querySelectorAll(".compare-structures figure").length === 2);
await button(word("Reject…", "Verwerfen…"), figures.first()).click();
await page.locator("form.judge input").fill("the N–H is missing");
await button(word("Reject", "Verwerfen"), page.locator("form.judge")).click();
await figures.first().locator(".judged").waitFor({ timeout: 40_000 });
const judged = (await project(page, "judgement")).list;
check("the judgement is about the one it was given for", judged.length === 1 && judged[0].smiles === items[1].smiles);
check("only that one is marked", (await page.locator(".candidate", { hasText: "N–H" }).count()) === 1);
await shot("tautomers");

for (const [i, c] of [
  [1, items[1]],
  [0, items[0]],
]) {
  await button(word("Conclude…", "Schluss ziehen…")).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByText(word("This structure fits best", "Diese Struktur passt am besten")).click();
  await dialog.locator("button[aria-haspopup=listbox]").click();
  await page.getByRole("option", { name: new RegExp(`^${i + 1}\\. `) }).click();
  await page.waitForTimeout(400);
  await button(word("Record conclusion", "Schluss festhalten"), dialog).click();
  await dialog.waitFor({ state: "detached", timeout: 40_000 });
  const standing = (await project(page, "outcome")).list.filter(x => !x.withdrawn);
  check(`concluded on ${c.smiles}`, standing.length === 1 && standing[0].smiles === c.smiles, standing[0]?.smiles);
  check(
    "that one is marked in the list",
    (await candidate(i).locator(".candidate-concluded").count()) === 1 &&
      (await page.locator(".candidate-concluded").count()) === 1,
  );
  await tab(word("Report", "Bericht"));
  await until(page, s => document.querySelector(".report")?.textContent.includes(s), c.smiles);
  const { structure, rival } = await request("report");
  check(
    "the report shows it and names the other as rival",
    structure.smiles === c.smiles && rival.candidate.key === c.key,
  );
  await shot(`report-${i + 1}`);
}

// Searches that end in different ways
const example = async () => {
  await workedExample(page, [0]);
  await request("settings.set", { live: { seconds: 4, solutions: 50_000 } });
};
const usual = {
  engine: null,
  time_limit_s: null,
  max_solutions: null,
  long_range: null,
  forbidden_rings: null,
  bredt: null,
  max_combinations: null,
  extra_lsd: null,
};
const search = async (settings, stopAfter = null) => {
  await command(page, "search.set", { ...usual, ...settings });
  const [run] = await command(page, "search.start", { long_range: null });
  if (stopAfter !== null) {
    await page.waitForTimeout(stopAfter);
    await shot("running");
    await command(page, "search.cancel", { run });
  }
  await until(
    page,
    async run => (await import("/src/core/project.ts")).useProject.getState().entities.get(run)?.state === "done",
    run,
  );
  return (await project(page, "run")).list.find(r => r.id === run);
};
await example();
const outcomes = [
  await search({ time_limit_s: 60, max_solutions: 20_000 }),
  await search({ time_limit_s: 60, max_solutions: 10 }),
  await search({ time_limit_s: 60, max_solutions: 20_000, forbidden_rings: [3, 4, 5, 6] }),
];
await command(page, "search.set", { ...usual, forbidden_rings: [] });
const links = (await project(page, "link")).list.map(l => l.id);
await command(page, "links.set", { links, status: "held", a: null, b: null, reach: null });
const going = page.locator(".remains .going");
await going.waitFor({ timeout: 10_000 });
const told = await going.textContent();
check("time and limit are on show", /^[1-4] (s of at most 4 s|s von höchstens 4 s), /.test(told), told);
await shot("live");
await page
  .getByRole("button", { name: word("Searches", "Suchen"), exact: true })
  .click()
  .catch(async () => {
    await page.getByText(word("Searches", "Suchen"), { exact: true }).click();
  });
outcomes.push(await search({ time_limit_s: 30, max_solutions: 200_000 }, 2300));
outcomes.push(await search({ time_limit_s: 2, max_solutions: 200_000 }));
console.log(`       ${outcomes.map(r => `${r.outcome} ${r.structures} ${r.seconds.toFixed(1)} s`).join(" · ")}`);
await until(page, n => document.querySelectorAll(".round").length === n, outcomes.length);
await page.waitForTimeout(500);
const heads = await page.locator(".round .round-head strong").allTextContents();
const different = new Set(outcomes.map(r => r.outcome)).size;
check(
  "as many wordings as ways to end",
  new Set(heads.map(h => h.replace(/\d+/g, "#"))).size === different,
  heads.join(" | "),
);
check("the limit of two seconds was kept", outcomes[4].outcome === "time_limit" && outcomes[4].seconds < 4);
await until(page, () => document.querySelectorAll(".going").length === 0, null, { timeout: 10_000 });
await shot("rounds");
await request("settings.set", { live: { seconds: 8, solutions: 3000 } });
await finish(browser);
