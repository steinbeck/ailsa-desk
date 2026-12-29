// Development only: ways to get a wrong structure past the doubts, as a reviewer found them, operated by hand on the example.
// Each of them has to be answered with words.
//   AILSA_DESK_PAGE=… node dev/check-doubts.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import { writeFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { check, command, finish, project, searched, start, until, workedExample } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const german = locale.startsWith("de");
const word = (en, de) => (german ? de : en);
const { browser, page } = await start({ scheme, locale, ratio: 2 });
const findings = [];
const shot = async name => {
  await page.waitForTimeout(250);
  await page.screenshot({ path: `${out}/doubts-${name}-${scheme}-${locale.slice(0, 2)}.png` });
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"])
    .analyze();
  for (const v of violations) findings.push(`${name}: ${v.id} ${v.nodes.map(n => n.target.join(" ")).join("; ")}`);
};
const button = (name, within = page) => within.getByRole("button", { name, exact: true });
const tab = name => page.getByRole("tab", { name }).click();
/** The entries as they are, to be counted by a program that knows nothing of the app. */
const keep = async name => {
  const entities = await page.evaluate(async () => [
    ...(await import("/src/core/project.ts")).useProject.getState().entities.values(),
  ]);
  writeFileSync(`${out}/${name}.json`, JSON.stringify({ entities }));
};
const undo = async () => {
  await page.keyboard.press("ControlOrMeta+Z");
  await page.waitForTimeout(150);
  await searched(page);
};
const list = page.locator(".doubt-list");
const said = async () => (await list.textContent()) ?? "";

await workedExample(page);
await tab(word("Doubts", "Zweifel"));
const whatIf = page.locator('section[aria-labelledby="doubts-whatif"]');
const reading = (peak, column) => whatIf.locator("tbody tr", { hasText: peak }).locator("td").nth(column);
const counted = () =>
  until(page, () => {
    const cells = [...document.querySelectorAll('section[aria-labelledby="doubts-whatif"] td')];
    return (
      cells.length > 0 &&
      cells.every(c => !c.textContent.includes("…")) &&
      !document.querySelector(".whatif[data-earlier]")
    );
  });
await counted();

// The usual reach, chosen by its button, takes the correlation out of nothing.
await reading(/HMBC 2\.6\d \/ 107/, 1)
  .locator("button")
  .click();
await page.waitForTimeout(150);
await searched(page);
await keep("usual-chosen");
const stability = page.locator('section[aria-labelledby="stability"]');
await button(word("Search with one and two", "Mit einer und zwei suchen"), stability).click();
await until(page, async () => {
  const { useProject } = await import("/src/core/project.ts");
  const rows = [...document.querySelectorAll('section[aria-labelledby="stability"] tbody tr')];
  return (
    useProject.getState().jobs.size === 0 && rows.length === 3 && rows.every(r => r.querySelector(".stability-first p"))
  );
});
await page.keyboard.press("Escape");
await list.locator("p").first().click();
check("its row stays where it was changed", (await reading(/HMBC 2\.6\d \/ 107/, 0).count()) === 1);
const rows = await stability.locator("tbody tr").allTextContents();
check("“2–3 bonds” is no promise: another one is first", rows[1].includes(word("Another one.", "Ein anderer.")), rows);
await undo();
await counted();

// Old numbers are never shown as those of now.
await page.evaluate(async () => {
  const { useProject } = await import("/src/core/project.ts");
  const before = useProject.getState().live.problem;
  globalThis.frames = { wrong: 0, old: 0 };
  const look = () => {
    const changed = useProject.getState().live?.problem !== before;
    const now = document.querySelectorAll(".whatif td[data-now]").length;
    if (changed && document.querySelector(".whatif[data-earlier]")) globalThis.frames.old++;
    if (changed && globalThis.frames.old === 0 && now > 0) globalThis.frames.wrong++;
    globalThis.frames.id = requestAnimationFrame(look);
  };
  look();
});
const used = (await project(page, "link")).list.filter(l => l.kind === "hmbc" && l.status === "used");
await command(page, "links.set", { links: used.slice(0, 22).map(l => l.id), status: "held" });
await page.locator(".whatif[data-earlier]").waitFor();
await whatIf.scrollIntoViewIfNeeded();
await shot("old-numbers");
const frames = await page.evaluate(() => {
  cancelAnimationFrame(globalThis.frames.id);
  return globalThis.frames;
});
// The change and its first picture may share a frame.
check("numbers of earlier entries are marked at once", frames.wrong <= 1 && frames.old > 0, JSON.stringify(frames));
await undo();
await counted();

// One correlation over four bonds
await reading(/HMBC 0\.93 \/ 163/, 2)
  .locator("button")
  .click();
await page.waitForTimeout(150);
await searched(page);
await until(
  page,
  () =>
    document.querySelector(".doubt-list")?.textContent.match(/more bonds than usual|mehr Bindungen gehen als üblich/) !=
    null,
);
check("a coupling allowed over four bonds is named", /0\.93\/163\.\d\d\): 4/.test(await said()));
check("the others are told from it", /(Except for|Bis auf) HMBC [^.]*0\.93\/163/.test(await said()));
await list.evaluate(e => e.scrollIntoView());
await shot("four-bonds");
check(
  "stability says that it stands apart",
  /0\.93\/163\.\d\d\).*2 (to|bis) 4/.test((await stability.locator(".stability-own").textContent()) ?? ""),
);
await stability.evaluate(e => e.scrollIntoView());
await shot("own-reach");
await undo();

// A shift taken away, and one typed wrongly
const edit = async (shift, text) => {
  const row = page.locator(".atom-row", { hasText: shift });
  await row.hover();
  await row.locator(".atom-edit").click();
  const field = page.getByLabel(word("Shift in ppm", "Verschiebung in ppm"));
  await field.fill(text);
  return field;
};
const field = await edit("163.11", "abc");
await field.press("Enter");
check("what is no number is refused", (await page.getByText(word("is not a number", "ist keine Zahl")).count()) > 0);
await field.fill("");
await field.press("Enter");
await until(page, () => !/163\.11/.test(document.querySelector("#side-left")?.textContent ?? ""));
await searched(page);
const first = page.locator(".candidate").first();
await until(page, () => /13.*14/.test(document.querySelector(".candidate")?.textContent ?? ""));
check("the shift is gone and the number compared is said", /13 (of|von) 14/.test(await first.textContent()));
await until(page, () => /1 (of|von) 14/.test(document.querySelector(".doubt-list")?.textContent ?? ""));
await shot("shift-missing");
await undo();
await (await edit("117.32", "139")).press("Enter");
await until(page, () => /139\.00/.test(document.querySelector(".objections")?.textContent ?? ""));
check(
  "a shift away from its signal is an objection in sight",
  /117\.\d/.test(await page.locator(".objections").textContent()),
);
await shot("shift-off");
await undo();

// Concluding on the second one
await button(word("Conclude…", "Schluss ziehen…")).click();
const window_ = page.getByRole("dialog");
await window_.getByRole("button", { name: /1\. 1\.9 ppm/ }).click();
await page.getByRole("option", { name: /^2\. / }).click();
await until(page, () => /andidate 2|Kandidat 2/.test(document.querySelector("[role=dialog]")?.textContent ?? ""));
const drafted = await window_.textContent();
check(
  "the draft is about the second one",
  drafted.includes(word("Candidate 2 fits the 13C shifts badly", "Kandidat 2 passt schlecht")),
);
await shot("conclude-second");
await button(word("Record conclusion", "Schluss festhalten"), window_).click();
await window_.waitFor({ state: "detached", timeout: 40_000 });
await until(page, () =>
  /andidate 2 fits|Kandidat 2 passt/.test(document.querySelector(".doubt-list")?.textContent ?? ""),
);
check("so are the doubts", (await said()).includes(word("another candidate comes first", "ein anderer Kandidat vorn")));
await tab(word("Report", "Bericht"));
const report = page.locator(".report");
await report.waitFor({ timeout: 20_000 });
const printed = await report.textContent();
check("and the report", printed.includes(word("Candidate 2 fits the 13C shifts badly", "Kandidat 2 passt schlecht")));
check(
  "nothing in it is about the first one",
  !printed.includes(word("in the first candidate", "beim ersten Kandidaten")),
);
await shot("report-second");

// What the sentences about shifts lead to
await report
  .locator(".claim", { hasText: word("Strongest rival", "Stärkster Rivale") })
  .first()
  .click();
const shifts = page.locator(".evidence-shifts");
await shifts.waitFor();
check("the rival leads to all 14 shifts", (await shifts.locator("tbody tr").count()) === 14);
const top = await shifts.locator("tbody tr").first().textContent();
check("the carbon that decides stands first", /^(199\.95|163\.11|142\.80|117\.32|107\.20)/.test(top), top);
await shot("evidence-shifts");
check(
  "the order gives its number",
  /\d\.\d (behind|dahinter)/.test((await page.locator(".candidate-behind").first().textContent()) ?? ""),
);
const methyl = await page
  .locator(".atom-row", { hasText: "17.83" })
  .locator(".atom-partners > [aria-hidden]")
  .textContent();
check("sure and doubtful partners are counted apart", methyl === "5+2!", methyl);
const bonds = report.locator(".claim", { hasText: word("These bonds follow", "Diese Bindungen ergeben sich") }).first();
if (await bonds.count()) {
  await bonds.click();
  await page.locator(".evidence-card").first().waitFor();
  check("a statement about bonds leads to its atoms", (await page.locator(".evidence-shifts").count()) === 0);
  check("with the lines given to the engine", /MULT/.test((await page.locator(".evidence").textContent()) ?? ""));
  await shot("evidence-atoms");
}
check("the exclamation mark is explained", (await page.locator(".atoms ~ .too-many.attention").count()) === 1);

// A quaternary carbon taken for an impurity: its cross-peaks still tell of it
await workedExample(page, [117.32]);
await tab(word("Doubts", "Zweifel"));
await until(page, () => /4 (at|bei) 117\.\d ppm/.test(document.querySelector(".doubt-list")?.textContent ?? ""));
check(
  "the line in the 13C spectrum is pointed out",
  (await said()).includes(word("has a line at 117.32 ppm", "hat bei 117.32 ppm eine Linie")),
);
await list.evaluate(e => e.scrollIntoView());
await shot("unseen-carbon");
await list
  .locator("li", { hasText: /117\.\d ppm/ })
  .getByRole("button", { name: word("Show", "Zeigen") })
  .first()
  .click();
const hmbc = page.locator('.plot-frame[aria-label="HMBC"]');
await hmbc.waitFor({ timeout: 10_000 }).catch(() => {});
check("showing them leads into the HMBC", (await hmbc.count()) === 1);
check("no raw brackets in the record", !/[⟨⟩]/.test(await page.locator("body").innerText()));
await page.waitForTimeout(800);
await shot("unseen-carbon-shown");

// An atom missing from the list: nothing is searched, and nobody judges by what is left
await workedExample(page, [0]);
const { list: atoms } = await project(page, "atom");
const gone = atoms.find(a => a.shift !== null && Math.abs(a.shift - 117.32) < 0.05).id;
await tab(word("Compare", "Vergleich"));
await page.locator(".idea-form input").first().fill("CC1CCC2(C)C(=O)c3ccoc3CC12C");
await page.keyboard.press("Enter");
await until(page, () => /CC1CCC2/.test(document.querySelector(".compare-structures")?.innerHTML ?? ""));
await command(page, "atoms.remove", { atoms: [gone] });
await page.waitForTimeout(1200);
const idea = (await page.locator(".compare").textContent()) ?? "";
check("one's own structure is not judged by the atoms left", !/13 (here|hier)|satisfies all|erfüllt alle/.test(idea));
await shot("atom-missing-idea");
await tab(word("Doubts", "Zweifel"));
await whatIf.waitFor();
check("nor is any reading counted", (await whatIf.locator("table").count()) === 0);
check("and the reason stands there", /C\b/.test((await whatIf.locator(".attention").first().textContent()) ?? ""));
await whatIf.scrollIntoViewIfNeeded();
await shot("atom-missing");

// Record the search, test the result with long-range couplings, then conclude: it rests on the search without them
await workedExample(page, [0]);
const present = (await project(page, "run")).list.length;
const atomsNow = new Map((await project(page, "atom")).list.map(a => [a.id, a]));
await page.evaluate(async () => (await import("/src/core/ranked.ts")).rankedRun());
await tab(word("Doubts", "Zweifel"));
await button(word("Search with one and two", "Mit einer und zwei suchen")).click();
await until(
  page,
  async n => {
    const { useProject } = await import("/src/core/project.ts");
    const { entities, jobs } = useProject.getState();
    return jobs.size === 0 && [...entities.values()].filter(e => e.type === "ranking").length === n;
  },
  present + 3,
);
await button(word("Conclude…", "Schluss ziehen…")).click();
await page.waitForTimeout(500);
await button(word("Record conclusion", "Schluss festhalten"), page.getByRole("dialog")).click();
await page.getByRole("dialog").waitFor({ state: "detached", timeout: 40_000 });
await tab(word("Report", "Bericht"));
await until(page, () => /(no\.|Nr\.) 1 (of|von) \d+/.test(document.querySelector(".report")?.textContent ?? ""));
const tested = await page.locator(".report").textContent();
check(
  "the report names the search without them",
  /(no\.|Nr\.) 1 (of|von) 7(?!\d)/.test(tested),
  tested.match(/(no\.|Nr\.) 1 (of|von) \d+/)?.[0],
);
check("and does not claim that entries were changed", !/changed after|wurden Einträge geändert/.test(tested));
await shot("tested-then-concluded");

// From here another entry: the misleading signal is used. Whatever is concluded now rests on a search with it
const misleading = (await project(page, "link")).list.find(l => {
  const [c, h] = [l.a, l.b].map(ids => ids.map(id => atomsNow.get(id)?.shift ?? 0));
  return l.kind === "hmbc" && c.some(x => Math.abs(x - 107.2) < 0.05) && h.some(x => Math.abs(x - 30.73) < 0.05);
});
await command(page, "links.set", { links: [misleading.id], status: "used", a: null, b: null, reach: null });
await searched(page);
for (const [name, number] of [
  [word("Several structures fit, the data do not decide", "Mehrere Strukturen passen, die Daten entscheiden nicht"), 4],
  [word("No structure found fits the data", "Keine gefundene Struktur passt zu den Daten"), 4],
  [word("The data are not enough", "Die Daten reichen nicht aus"), 4],
]) {
  const before = (await project(page, "run")).list.length;
  await button(word("Conclude…", "Schluss ziehen…")).click();
  await page.getByRole("dialog").getByText(name).first().click();
  await page.waitForTimeout(400);
  await button(word("Record conclusion", "Schluss festhalten"), page.getByRole("dialog")).click();
  await page.getByRole("dialog").waitFor({ state: "detached", timeout: 40_000 });
  await tab(word("Report", "Bericht"));
  await until(page, () => /(no\.|Nr\.) 1 (of|von) 4(?!\d)/.test(document.querySelector(".report")?.textContent ?? ""));
  const words = await page.locator(".report").textContent();
  const runs = (await project(page, "run")).list;
  const standing = (await project(page, "outcome")).list.find(c => !c.withdrawn);
  check(`${name}: 1 of ${number}, 8.5 ppm`, /8\.5 ppm/.test(words) && !/1\.9 ppm mean|1\.9 ppm mittlere/.test(words));
  check("it names its search", runs.find(r => r.id === standing.run)?.structures === number, standing.run);
  check("searched once for all of them", runs.length === before + (before === present + 3 ? 1 : 0), `${runs.length}`);
}
await shot("no-candidate");

// Concluded, and then the entries change: what stands beside the numbers has to say that it is about others
await workedExample(page, [0]);
await button(word("Conclude…", "Schluss ziehen…")).click();
await page.getByRole("dialog").getByText(word("This structure fits best", "Diese Struktur passt am besten")).click();
await page.waitForTimeout(400);
await button(word("Record conclusion", "Schluss festhalten"), page.getByRole("dialog")).click();
await page.getByRole("dialog").waitFor({ state: "detached", timeout: 40_000 });
const beside = page.locator(".conclusion");
const guide = page.locator(".guide");
const changedSince = word("Entries have changed since", "Seither wurden Einträge geändert");
check("a fresh conclusion is about the entries as they are", !(await beside.textContent()).includes(changedSince));
const all = (await project(page, "link")).list.filter(l => l.kind === "hmbc");
const shiftOf = new Map((await project(page, "atom")).list.map(a => [a.id, a.shift]));
const joining = (c, h) =>
  all.find(
    l => l.a.some(i => Math.abs(shiftOf.get(i) - c) < 0.05) && l.b.some(i => Math.abs(shiftOf.get(i) - h) < 0.05),
  ).id;
const turn = async (id, status) => {
  await command(page, "links.set", { links: [id], status, a: null, b: null, reach: null });
  await searched(page);
  await page.waitForTimeout(600);
};
for (const [id, name] of [
  [joining(107.2, 30.73), "conclusion-other-list"],
  [joining(163.11, 17.83), "conclusion-nothing-fits"],
]) {
  await turn(id, "used");
  const stands = await beside.textContent();
  check(`${name}: it says that entries have changed`, stands.includes(changedSince), stands);
  check(
    `${name}: and claims no longer to fit best`,
    !stands.includes(word("This structure fits best", "Diese Struktur passt am besten")),
  );
  const why = word("The structure of the conclusion", "Die Struktur des Schlusses");
  check(`${name}: said beside it`, (await page.locator(".objections").textContent()).includes(why));
  await tab(word("Doubts", "Zweifel"));
  check(`${name}: and under the doubts`, (await said()).includes(why));
  await tab(word("Compare", "Vergleich"));
  await shot(name);
  if (name.endsWith("fits")) {
    check(
      "the line at the top speaks",
      (await guide.textContent()).includes(word("No structure fits", "Keine Struktur passt")),
    );
    await button(word("See why", "Nachsehen, warum"), guide).click();
    await page.locator('section[aria-labelledby="doubts-blame"]').waitFor();
    await shot("led-to-why");
  }
  await turn(id, "held");
}
check("back again, back to being about them", !(await beside.textContent()).includes(changedSince));

// One atom read wrongly while a hydrogen is open elsewhere: one change, named once
const list_ = (await project(page, "atom")).list;
const carbonOf = shift => list_.find(a => a.shift !== null && Math.abs(a.shift - shift) < 0.05).id;
const [first_, last_] = list_.filter(a => a.element === "O").map(a => a.id);
const same_ = { shift: null, hydrogens: null, hybrid: null, charge: null, valence: null, proton_shifts: null };
const usual_ = { engine: null, time_limit_s: null, max_solutions: null, long_range: null, bredt: null };
await command(page, "atoms.set", { ...same_, atom: first_, hybrid: ["sp2"] });
await command(page, "bonds.add", { a: carbonOf(199.95), b: first_ });
await command(page, "search.set", {
  ...usual_,
  forbidden_rings: [3, 4, 7, 8],
  max_combinations: null,
  extra_lsd: null,
});
await command(page, "atoms.set", { ...same_, atom: last_, hydrogens: [0, 1] });
await command(page, "atoms.set", { ...same_, atom: carbonOf(28.54), hydrogens: [1] });
await searched(page);
await tab(word("Doubts", "Zweifel"));
const blame = page.locator('section[aria-labelledby="doubts-blame"]');
await blame.and(page.locator('[aria-busy="false"]')).waitFor({ timeout: 60_000 });
const changes = await blame.locator("li").allTextContents();
check("nothing is named twice", new Set(changes).size === changes.length, changes.join(" | "));
check(
  "one change is called one",
  (await blame.textContent()).includes(
    word("Or one atom is not what was assumed", "Oder ein Atom ist nicht, was angenommen wurde"),
  ),
);
await blame.scrollIntoViewIfNeeded();
await shot("one-change");
check("everything was tried, so nothing more is said", (await blame.locator(".blame-untried").count()) === 0);
// The same answer as from a computer that had no time for all: the change stays, and that it was not all is said.
await page.evaluate(() => {
  const read = JSON.parse;
  JSON.parse = (...given) => {
    const value = read(...given);
    if (value?.result?.all_atoms) value.result.all_atoms = false;
    return value;
  };
});
await tab(word("Report", "Bericht"));
await tab(word("Doubts", "Zweifel"));
await blame.locator(".blame-untried").waitFor({ timeout: 60_000 });
check(
  "that not everything was tried is said beside what was found",
  (await blame.locator("li").count()) > 0 &&
    (await blame.locator(".blame-untried").textContent()).includes(word("There was no time", "reichte die Zeit nicht")),
);
await blame.scrollIntoViewIfNeeded();
await shot("not-all-tried");
check("every view is accessible", findings.length === 0, findings.join("\n       "));
await finish(browser);
