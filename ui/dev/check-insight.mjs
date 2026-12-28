// Development only: what a result rests on, operated on the example: testing a structure of one's own, the searches one after
// another, whether the first candidate stays first, what the result would be without an assumption, and
// what separates candidates or is common to all of them.
//   AILSA_DESK_PAGE=… node dev/check-insight.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import AxeBuilder from "@axe-core/playwright";
import { check, finish, project, start, until } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const german = locale.startsWith("de");
const word = (en, de) => (german ? de : en);
const { browser, page } = await start({ scheme, locale, ratio: 2 });
const findings = [];
/** A picture to look at, and the rules for accessibility on the same view. */
const shot = async name => {
  await page.screenshot({ path: `${out}/insight-${name}-${scheme}-${locale.slice(0, 2)}.png` });
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"])
    .analyze();
  for (const v of violations) findings.push(`${name}: ${v.id} ${v.nodes.map(n => n.target.join(" ")).join("; ")}`);
};
const button = (name, within = page) => within.getByRole("button", { name, exact: true });
const tab = name => page.getByRole("tab", { name }).click();
const settled = () =>
  until(page, async () => {
    const { useProject } = await import("/src/core/project.ts");
    const { useCandidates } = await import("/src/core/candidates.ts");
    const { live } = useProject.getState();
    return (
      live?.state.is === "done" && (live.state.structures === 0 || useCandidates.getState().problem === live.problem)
    );
  });
const act = (cmd, args) =>
  page.evaluate(async ({ cmd, args }) => (await (await import("/src/core/client.ts")).run(cmd, args)).created, {
    cmd,
    args,
  });

const RIGHT = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

// Without the tour, which may be half done from an earlier time.
await page.locator(".start").waitFor();
await page.evaluate(async () => {
  const { request } = await import("/src/core/client.ts");
  await request("project.new");
  await request("example.open");
});
await until(page, async () => {
  const { useProject } = await import("/src/core/project.ts");
  const kinds = [...useProject.getState().entities.values()].map(e => e.kind);
  return ["carbon", "cosy", "hmbc"].every(k => kinds.includes(k));
});
await act("sample.set", { formula: "C14H18O2" });
const spectra = Object.fromEntries((await project(page, "spectrum")).list.map(s => [s.kind, s.id]));
await act("peaks.pick", { spectrum: spectra.carbon, min_snr: 8 });
const grease = (await project(page, "peak")).list.filter(p => Math.abs(p.at[0] - 29.71) < 0.05).map(p => p.id);
await act("peaks.set_role", { peaks: grease, role: "impurity" });
await act("atoms.propose", {});
for (const kind of ["cosy", "hmbc"])
  await act("links.propose", { spectrum: spectra[kind], tolerance_indirect: 0, tolerance_proton: 0 });
await settled();

// One's own idea
await page.keyboard.press("ControlOrMeta+K");
await page.keyboard.type(word("own", "Vermutung"));
await page.keyboard.press("Enter");
const field = page.locator(".idea-field");
await page.waitForFunction(() => document.activeElement?.classList.contains("idea-field"));
await page.keyboard.type(RIGHT);
await page.keyboard.press("Enter");
const answer = page.locator(".idea-answer");
await answer.waitFor();
check(
  "the right structure is on the first place",
  (await answer.textContent()).includes(word("place 1 of", "Platz 1 von")),
);
check("it is not shown twice", (await page.locator(".compare-structures figure").count()) === 2);
await shot("idea-found");

// Drawn instead of written, starting from the one just tested
const verdict = () => answer.getAttribute("data-verdict");
const test = async wanted => {
  await button(word("Test", "Prüfen")).click();
  await page.waitForFunction(v => document.querySelector(".idea-answer")?.getAttribute("data-verdict") === v, wanted);
};
await button(word("Draw", "Zeichnen")).click();
check("the drawing starts with it", (await page.locator('.editor [data-place^="a"]').count()) === 16);
// The twelfth atom is the methyl group at 19.70 ppm.
await page.locator('[data-place="a11"]').focus();
await page.keyboard.press("Delete");
await test("other_atoms");
check("without a methyl group it is another formula", true, await answer.textContent());
await shot("idea-drawn");
await page.locator('[data-place="a0"]').focus();
await page.keyboard.press("ControlOrMeta+z");
await test("among");
check("drawn back it is a candidate again", (await verdict()) === "among", await answer.textContent());
await button(word("Write", "Schreiben")).click();

const at = (list, shift) => list.find(a => a.shift !== null && Math.abs(a.shift - shift) < 0.06).id;
const atoms = (await project(page, "atom")).list;
const misleading = (await project(page, "link")).list.find(
  l => l.kind === "hmbc" && l.a.includes(at(atoms, 107.2)) && l.b.includes(at(atoms, 29.43)),
);
await act("links.set", { links: [misleading.id], status: "used" });
await settled();
await page.waitForFunction(() => document.querySelector('.idea-answer[data-verdict="excluded"]'));
const entries = answer.locator(".against li");
check("a misleading peak alone excludes it", (await entries.count()) === 1, await entries.first().textContent());
check("it stands beside the candidates", (await page.locator(".idea-name").count()) === 1);
await page.waitForTimeout(400);
await shot("idea-excluded");
await button(word("Show signal", "Signal zeigen"), answer).click();
await page.locator('.plot-frame[aria-label="HMBC"] canvas').first().waitFor();
await page.waitForTimeout(500);
await shot("idea-signal");
await tab(word("Compare", "Vergleich"));

for (const [text, says] of [
  ["C1CC", word("not a structure", "keine lesbare")],
  ["CCO", word("other atoms", "anderen Atomen")],
]) {
  await field.fill(text);
  await button(word("Test", "Prüfen")).click();
  await page.waitForFunction(says => document.querySelector(".idea")?.textContent.includes(says), says);
  check(`“${text}” is answered in words`, true);
}
await shot("idea-other");
await button(word("Clear", "Leeren")).click();
check("cleared", (await field.inputValue()) === "" && (await page.locator(".idea-answer").count()) === 0);

// Rounds: the misleading peak is still used. Until the new candidates are there, the old ones are marked as such.
await page.evaluate(() => {
  globalThis.marked = 0;
  new MutationObserver(() => {
    if (document.querySelector(".candidates[data-stale] .attention")) globalThis.marked++;
  }).observe(document.body, { subtree: true, childList: true, attributes: true });
});
await act("links.set", { links: [misleading.id], status: "held" });
await settled();
check("candidates of the earlier entries are marked", (await page.evaluate(() => globalThis.marked)) > 0);
await page.waitForFunction(() => !document.querySelector(".candidates[data-stale]"));
await page.getByRole("radio", { name: word("Searches", "Suchen"), exact: true }).check({ force: true });
await shot("rounds-none");
const record = button(word("Record this search", "Diese Suche festhalten"));
const rounds = page.locator(".round");
const searched = n =>
  until(
    page,
    async n => {
      const { useRounds } = await import("/src/insight/rounds.ts");
      const { list } = useRounds.getState();
      const last = list.at(-1);
      // The ranking comes after the search and tells whether the first one stays.
      return list.length === n && last.state === "done" && (n === 1 || last.first_stays !== null);
    },
    n,
  );
await record.click();
await searched(1);
check("nothing new to record", await record.isDisabled());
await act("links.set", { links: [misleading.id], status: "used" });
await settled();
await record.click();
await searched(2);
check("the first search only counts its entries", (await rounds.first().locator(".shifts li").count()) === 1);
check("one change since the search before", (await rounds.nth(1).locator(".shifts li").count()) === 1);
const effect = await rounds.nth(1).textContent();
check("its effect is said", effect.includes(word("3 structures dropped out.", "3 Strukturen fielen weg.")), effect);
check("another candidate is first", effect.includes(word("Another candidate", "Ein anderer Kandidat")));
check("only the last one belongs to the entries", (await page.locator(".round[data-current]").count()) === 1);
await shot("rounds");
await rounds
  .first()
  .getByRole("button", { name: word("Go back to these", "Zu diesen zurück") })
  .click();
await page.waitForFunction(() => document.querySelector(".round")?.hasAttribute("data-current"));
const status = async () => (await project(page, "link")).list.find(l => l.id === misleading.id).status;
check("the peak is held again", (await status()) === "held", await status());
check("the other one is out of date", (await page.locator(".round[data-current]").count()) === 1);
await settled();
await shot("rounds-back");
await page.keyboard.press("ControlOrMeta+Z");
await page.waitForFunction(() => document.querySelectorAll(".round")[1]?.hasAttribute("data-current"));
check("one undo leads back", (await status()) === "used", await status());

// Stability: with the misleading peak in use another one is first as soon as one correlation may be long
await settled();
await tab(word("Doubts", "Zweifel"));
const stability = page.locator('section[aria-labelledby="stability"]');
const row = n => stability.locator("tbody tr").nth(n);
await stability.waitFor();
for (const n of [1, 2])
  check(`${n}: not searched yet`, (await row(n).textContent()).includes(word("not searched", "nicht gesucht")));
await button(word("Search with one and two", "Mit einer und zwei suchen"), stability).click();
await button(word("Stop", "Anhalten"), stability).waitFor();
const searchedBoth = () =>
  until(page, async () => {
    const { useProject } = await import("/src/core/project.ts");
    const rows = [...document.querySelectorAll('section[aria-labelledby="stability"] tbody tr')];
    return (
      useProject.getState().jobs.size === 0 &&
      rows.length === 3 &&
      rows.every(r => r.querySelector(".stability-first p"))
    );
  });
await searchedBoth();
const another = word("Another one.", "Ein anderer.");
check("another one is first", (await row(1).textContent()).includes(another), await row(1).textContent());
check("the misleading peak is named", (await row(1).locator("li").count()) === 1);
const objection = page.locator('.doubt[data-weight="objection"]', {
  hasText: word("one correlation may span", "Darf eine Korrelation"),
});
check("it is an objection to the result", (await objection.count()) === 1);
await page.waitForTimeout(300);
await shot("stability-other");
await button(word("Compare", "Vergleichen"), row(1)).click();
await page.locator('.idea-answer[data-verdict="excluded"]').waitFor();
check("the way leads to the comparison", (await field.inputValue()).length > 5);
await button(word("Clear", "Leeren")).click();
await act("links.set", { links: [misleading.id], status: "held" });
await settled();
await tab(word("Doubts", "Zweifel"));
await button(word("Search with one and two", "Mit einer und zwei suchen"), stability).click();
await searchedBoth();
const same = word("The same.", "Derselbe.");
check("without it the first one stays", (await stability.getByText(same).count()) === 2);
await page.waitForTimeout(300);
await shot("stability-same");

// Comparison: what separates the first two, judging one of them
await tab(word("Compare", "Vergleich"));
const between = page.locator(".differing");
await between.waitFor();
await until(page, async () => (await import("/src/core/project.ts")).useProject.getState().jobs.size === 0);
const lines = between.locator("tbody tr");
check("correlations that separate the two", (await lines.count()) > 0, await lines.allTextContents());
check(
  "one of the two is out of reach in each",
  (await lines.locator("strong.attention").count()) >= (await lines.count()),
);
check("bonds only one of them has are underlaid", (await page.locator(".bonds-marked path").count()) > 1);
await page.locator(".compare").evaluate(e => e.scrollTo(0, 0));
await page.waitForTimeout(200);
await shot("compare");
const second = page.locator(".compare-structures figure").nth(1);
await button(word("Reject…", "Verwerfen…"), second).click();
const reason = word("Four-membered ring with strain", "Gespannter Vierring");
await page.keyboard.type(reason);
await shot("compare-reason");
await page.keyboard.press("Enter");
await second.locator('.judged[data-verdict="rejected"]').waitFor();
check("the reason stands beside the structure", (await second.textContent()).includes(reason));
check("and in the list of candidates", (await page.locator(".candidate .judged").textContent()).includes(reason));
await shot("compare-judged");
await tab(word("Report", "Bericht"));
await page.getByText(reason).first().waitFor({ timeout: 20_000 });
check("and in the report", true);
await tab(word("Compare", "Vergleich"));
await page.getByRole("radio", { name: word("All 6", "Alle 6") }).check({ force: true });
await page.locator(".shared").waitFor();
await page.waitForTimeout(300);
await shot("shared-few");

// More than a thousand: without COSY and the weaker part of the HMBC
const peaks = new Map((await project(page, "peak")).list.map(p => [p.id, p]));
const all = (await project(page, "link")).list;
const hmbc = all.filter(l => l.kind === "hmbc" && l.status === "used");
hmbc.sort((a, b) => (peaks.get(b.peak)?.snr ?? 0) - (peaks.get(a.peak)?.snr ?? 0));
const weak = hmbc.slice(Math.floor(hmbc.length * 0.45));
await act("links.set", { links: [...weak, ...all.filter(l => l.kind === "cosy")].map(l => l.id), status: "held" });
await settled();
await page.waitForFunction(() => /[1-9]\u202f\d{3}/.test(document.querySelector(".shared h3")?.textContent ?? ""));
const count = await page.locator(".shared h3").first().textContent();
check("more than 1000 are summed up, unasked", true, count);
check("solid and dashed bonds", (await page.locator(".shared .bonds [data-open]").count()) > 3);
const measure = page.locator(".shared .link-table tbody tr");
check("measurements that would divide them", (await measure.count()) > 3, await measure.first().textContent());
await page.waitForTimeout(300);
await shot("shared-many");

// Assumptions: the C=O taken from the shift alone, and what would be left without it
const before = await page.locator(".remains-number").textContent();
await page.getByRole("button", { name: word(/Yes, bond it to O1/, /Ja, mit O1 verbinden/) }).click();
await settled();
await page.waitForFunction(b => document.querySelector(".remains-number")?.textContent !== b, before);
const after = await page.locator(".remains-number").textContent();
await tab(word("Doubts", "Zweifel"));
const assumed = page.locator('section[aria-labelledby="assumptions"]');
await assumed.waitFor();
check("nothing is counted unasked", (await assumed.locator(".carries").count()) === 0);
await button(word("Count without each", "Ohne jedes zählen"), assumed).click();
const whole = assumed.getByText(word("without “O1 sp2” as well", "auch ohne „O1 sp2“"));
await whole.waitFor();
check(
  "without the C=O there would be as many as before",
  (await whole.textContent()).includes(before),
  `${after}; ${await assumed.locator("li").allTextContents()}`,
);
await assumed.scrollIntoViewIfNeeded();
await page.waitForTimeout(300);
await shot("assumed");
await page.keyboard.press("ControlOrMeta+Z");
await whole.waitFor({ state: "detached" });
check("the rule about bridgeheads is there from the start", (await assumed.locator("li").count()) === 1);
await settled();
await tab(word("Compare", "Vergleich"));
await measure.first().waitFor();
await button(
  word("Look there", "Dort nachsehen"),
  measure.filter({ hasText: word("not entered", "nicht eingetragen") }).first(),
).click();
await page.locator('.plot-frame[aria-label="HMBC"] canvas, .plot-frame[aria-label="COSY"] canvas').first().waitFor();
await page.waitForTimeout(500);
await shot("shared-place");
check("every view is accessible", findings.length === 0, findings.join("\n       "));
await finish(browser);
