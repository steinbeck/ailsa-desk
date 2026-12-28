// Development only: what a result rests on, operated on the example: testing a structure of one's own.
//   AILSA_DESK_PAGE=… node dev/check-insight.mjs <folder for pictures> [light|dark] [en-GB|de-DE]
import { check, finish, project, start } from "./operate.mjs";

const [out = ".", scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const german = locale.startsWith("de");
const word = (en, de) => (german ? de : en);
const { browser, page } = await start({ scheme, locale, ratio: 2 });
const shot = name => page.screenshot({ path: `${out}/insight-${name}-${scheme}-${locale.slice(0, 2)}.png` });
const button = (name, within = page) => within.getByRole("button", { name, exact: true });
const tab = name => page.getByRole("tab", { name }).click();
const settled = () =>
  page.waitForFunction(async () => {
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
await page.waitForSelector(".chip");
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
await button(word("Show signal", "Signal zeigen")).click();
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
await finish(browser);
