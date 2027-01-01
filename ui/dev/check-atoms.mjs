// Development only: what the form of an atom, the formula and the question about bonds do, with mouse and keyboard. A nitro
// compound, a sulfone and a salt that no spectrum gives away, equivalent atoms, and a new name that decides nothing.
//
//   AILSA_DESK_PAGE=… node dev/check-atoms.mjs [<folder for pictures>]
import { check, finish, openAtom, project, start } from "./operate.mjs";

const out = process.argv[2];
let browser;

const words = {
  "en-GB": {
    formulaWord: "molecular formula",
    peaksWord: "¹³C peaks",
    empty: "Start without spectra",
    apply: "Apply",
    formula: "Molecular formula",
    name: "Name",
    count: "Equivalent atoms",
    bonds: "Bonds",
    charge: "Charge",
    hydrogens: "Hydrogens",
    doubts: "Doubts",
    spectra: "Spectra",
    search: "Search nitro group and N-oxide as well",
    known: "Yes, I know that",
    assumed: "no nitro group, no N-oxide",
    odd: "is odd",
    equivalent: "Yes, they are equivalent",
    uncharged: "charge",
  },
  "de-DE": {
    formulaWord: "Summenformel",
    peaksWord: "¹³C-Signale",
    empty: "Ohne Spektren beginnen",
    apply: "Übernehmen",
    formula: "Summenformel",
    name: "Name",
    count: "Gleichwertige Atome",
    bonds: "Bindungen",
    charge: "Ladung",
    hydrogens: "Wasserstoffe",
    doubts: "Zweifel",
    spectra: "Spektren",
    search: "Auch Nitrogruppe und N-Oxid suchen",
    known: "Ja, das weiß ich",
    assumed: "keine Nitrogruppe, kein N-Oxid",
    odd: "ist ungerade",
    equivalent: "Ja, sie sind gleichwertig",
    uncharged: "Ladung",
  },
};

for (const [locale, scheme] of [
  ["en-GB", "light"],
  ["de-DE", "dark"],
]) {
  await browser?.close();
  const opened = await start({ locale, scheme, ratio: 1.5 });
  browser = opened.browser;
  const { page } = opened;
  const w = words[locale];
  const say = (what, fine, detail) => check(`${locale}, ${scheme}: ${what}`, fine, detail);
  const shot = async name => {
    await page.waitForTimeout(250);
    if (out) await page.screenshot({ path: `${out}/${locale.slice(0, 2)}-${name}.png` });
  };
  const run = (cmd, args) =>
    page.evaluate(async ({ cmd, args }) => (await (await import("/src/core/client.ts")).run(cmd, args)).created, {
      cmd,
      args,
    });
  const atoms = async () => (await project(page, "atom")).list;
  const named = async label => (await atoms()).find(a => a.label === label);
  /** The formula, typed into its field as a person would. */
  const type = async text => {
    await page.getByRole("textbox", { name: w.formula }).click();
    await page.getByRole("textbox", { name: w.formula }).fill(text);
    if (text.endsWith("+")) await shot("formula-of-an-ion");
    await page.keyboard.press("Enter");
    await page.waitForTimeout(250);
  };
  const edit = async label => {
    const row = page.locator(".atom-row", { has: page.locator(".atom-label", { hasText: new RegExp(`^${label}$`) }) });
    await openAtom(row);
  };
  /** A set of answers: several may hold for hydrogens and bonds, one for the charge. */
  const answers = name => page.getByRole("toolbar", { name }).or(page.getByRole("radiogroup", { name }));
  const press = (name, answer) => answers(name).locator(answer).click();
  const apply = async () => {
    await page.getByRole("button", { name: w.apply }).click();
    await page.locator("form.form").waitFor({ state: "detached" });
  };
  const state = () =>
    page.evaluate(async () => (await import("/src/core/project.ts")).useProject.getState().live?.state ?? null);
  const settled = async () => {
    const end = Date.now() + 30_000;
    while (!["done", "idle", "off"].includes((await state())?.is)) {
      if (Date.now() > end) throw new Error(`the search does not end: ${JSON.stringify(await state())}`);
      await page.waitForTimeout(50);
    }
  };
  /** SMILES of what is left, best first. */
  const left = async () => {
    await page.waitForTimeout(500);
    await settled();
    return page.evaluate(async () => {
      const { request } = await import("/src/core/client.ts");
      return (await request("candidates", { most: 50 })).items.map(c => c.smiles);
    });
  };
  const fresh = async () => {
    await page.evaluate(async () => (await import("/src/core/client.ts")).request("project.new"));
    await page.waitForTimeout(250);
  };
  const add = (element, hydrogens, hybrid, shift) =>
    run("atoms.add", { element, hydrogens, hybrid, proton_shifts: [], ...(shift ? { shift } : {}) });

  await page.getByRole("button", { name: w.empty }).click();
  await page.waitForSelector(".frame .views");

  // Nitrobenzene: the usual three bonds at N exclude it, and nothing said so.
  await type("C6H5NO2");
  // The hint beside the empty list names only what is missing; the formula is there now. Christoph met the opposite on Linux.
  const hint = async () => (await page.locator("#side-left .empty").first().innerText()).trim();
  say("the hint no longer asks for the formula", !(await hint()).includes(w.formulaWord), await hint());
  say("but still for the 13C peaks", (await hint()).includes(w.peaksWord), await hint());
  const shifts = [148.2, 134.6, 129.4, 129.3, 123.6, 123.5];
  const ring = [];
  for (const [i, s] of shifts.entries()) ring.push((await add("C", [i === 0 ? 0 : 1], ["sp2"], s))[0]);
  await add("N", [0, 1, 2], ["sp2", "sp3"]);
  await add("O", [0, 1], ["sp2", "sp3"]);
  await add("O", [0, 1], ["sp2", "sp3"]);
  const pairs = "02 03 04 05 14 15 23 24 35 41 45 51 54 42 53 21 31".split(" ");
  for (const [a, b] of pairs)
    await run("links.add", { kind: "hmbc", a: [ring[a]], b: [ring[b]], status: "used", reach: null });
  const NITRO = "O=[N+]([O-])c1ccccc1";
  say("the nitro compound is not among the structures at first", !(await left()).includes(NITRO));
  const question = await page.locator(".guide").innerText();
  say("the next question names the assumption", question.includes("N1") && question.includes(w.assumed), question);
  await shot("guide-asks");
  await page.getByRole("tab", { name: w.doubts }).click();
  await page.locator(".doubt", { hasText: w.assumed }).waitFor();
  say("so do the doubts", (await page.locator(".doubt", { hasText: w.assumed }).count()) === 1);
  say("and the list of what is assumed", (await page.locator(".assumed", { hasText: w.assumed }).count()) === 1);
  await shot("doubts");
  await edit("N1");
  say("the form says it as well", (await page.locator(".assumed-bonds", { hasText: w.assumed }).count()) === 1);
  await shot("form-of-nitrogen");
  await page.keyboard.press("Escape");
  await page.locator(".guide").getByRole("button", { name: w.search }).click();
  const found = await left();
  say("with the question open it comes first", found[0] === NITRO && found.length > 1, found.join(" "));
  say("and nothing is assumed any more", (await page.locator(".doubt", { hasText: w.assumed }).count()) === 0);
  await edit("N1");
  await press(w.bonds, "[aria-label^='3:']");
  await shot("form-of-a-nitro-group");
  await apply();
  const five = await left();
  say("five bonds alone leave nothing else", five.length === 1 && five[0] === NITRO, five.join(" "));
  await shot("nitrobenzene");

  // A salt. Without the charge there is no such molecule, and the refusal says how to write it.
  await fresh();
  await type("C5H14NO");
  const notice = await page.locator(".notice, .notice-line").allInnerTexts();
  say("a formula without its charge is refused with help", notice.join().includes("C5H14NO+"), notice.join());
  await type("C5H14NO+");
  const sample = (await project(page, "sample")).list[0];
  say("the charge is taken from the formula", sample.formula === "C5H14NO" && sample.charge === 1);
  say("and shown", (await page.getByRole("textbox", { name: w.formula }).inputValue()) === "C₅H₁₄NO⁺");
  for (const [h, s] of [
    [3, 54.1],
    [3, 54.2],
    [3, 54.3],
    [2, 55.8],
    [2, 67.6],
  ])
    await add("C", [h], ["sp3"], s);
  await add("N", [0], ["sp3"]);
  await add("O", [0, 1], ["sp3"]);
  await page.waitForTimeout(400);
  const waits = await page.locator("aside").last().innerText();
  say("without a charged atom the search says what is missing", waits.includes(w.uncharged), waits.split("\n")[2]);
  await shot("charge-missing");
  // The guide asks for it; here it is entered in the form and, further below, answered with the button.
  await edit("N1");
  await press(w.charge, "text='+1'");
  say("a charged nitrogen is not asked about its bonds", (await answers(w.bonds).count()) === 0);
  await shot("form-of-a-cation");
  await apply();
  const ion = await left();
  say("the cation is found", ion.includes("C[N+](C)(C)CCO"), ion.join(" "));
  await shot("choline");
  await run("atoms.set", { atom: (await named("N1")).id, charge: 0 });
  await page.locator(".guide").getByRole("button", { name: "N1", exact: true }).click();
  say("the guide asks which atom has the charge", (await left()).length === ion.length);

  // Double bonds against the formula.
  await fresh();
  await type("C3H6O");
  await add("C", [3], ["sp3"], 30);
  await add("C", [3], ["sp3"], 31);
  await add("C", [0], ["sp2"], 206);
  await add("O", [0], ["sp3"]);
  const balance = await page.locator(".balance").innerText();
  say("a lonely sp2 atom is noticed", balance.includes(w.odd), balance);
  await shot("odd-number");
  await edit("O1");
  await press(w.hydrogens, "text='OH'");
  await page.keyboard.press("Escape");
  say("leaving the form changes nothing", (await named("O1")).hydrogens.allowed.join() === "0");

  // Two carbons with one line. The atom without a signal of its own becomes the second.
  await fresh();
  await type("C10H12O");
  const pair = (await add("C", [1], ["sp2"], 126.85))[0];
  await run("links.add", { kind: "hmbc", a: [(await add("C", [0], ["sp2"], 158.5))[0]], b: [pair], status: "used" });
  const before = (await project(page, "atom")).steps;
  await edit("C1");
  await page.getByRole("textbox", { name: w.count }).fill("2");
  await page.keyboard.press("Tab");
  await shot("equivalent");
  await apply();
  const twins = (await atoms()).filter(a => a.shift === 126.85);
  say("two equivalent atoms with one line", twins.length === 2 && twins.every(a => a.equivalent === "C1"));
  say("in one step", (await project(page, "atom")).steps === before + 1);
  say(
    "hydrogens stay what they were",
    twins[0].hydrogens.origin.from === "human" && twins[0].hydrogens.basis.en === "",
  );

  // The example: proposals keep their reasons if only the name is changed.
  await page.evaluate(async () => (await import("/src/core/actions.ts")).openExample());
  await page.getByRole("tab", { name: w.spectra }).click();
  await page.waitForSelector(".chip");
  await run("sample.set", { formula: "C14H18O2" });
  const carbon = (await project(page, "spectrum")).list.find(s => s.label === "13C").id;
  await run("peaks.pick", { spectrum: carbon, min_snr: 8 });
  const grease = (await project(page, "peak")).list.filter(p => Math.abs(p.at[0] - 29.71) < 0.05);
  await run("peaks.set_role", { peaks: grease.map(p => p.id), role: "impurity" });
  await run("atoms.propose", {});
  const was = await named("C4");
  await edit("C4");
  const reasons = await page.locator("form.form .reason").allInnerTexts();
  say("both reasons are shown", reasons.length === 2 && reasons.every(Boolean), reasons.join(" | "));
  await shot("form-of-a-carbon");
  await page.getByRole("textbox", { name: w.name }).fill("C-3a");
  await apply();
  const now = await named("C-3a");
  say(
    "a new name decides nothing",
    JSON.stringify([was.hydrogens, was.hybrid]) === JSON.stringify([now.hydrogens, now.hybrid]),
  );

  // A second atom on a line that has one already. The first keeps it.
  const second = (await add("C", [1], ["sp2"]))[0];
  await page.locator(".chip", { hasText: /^13C$/ }).click();
  await page.locator(".plot-area").first().focus();
  await page.keyboard.press("a");
  await page.locator(".peak-label", { hasText: "142.8" }).click();
  await page.locator(".assign").waitFor();
  const own = (await atoms()).find(a => a.id === second).label;
  const choice = page.locator(".assign-list li", { has: page.getByText(own, { exact: true }) });
  await shot("assign");
  await choice.locator(".assign-also").click();
  await page.waitForTimeout(200);
  const on = async () => (await atoms()).filter(a => a.shift !== null && Math.abs(a.shift - 142.8) < 0.05);
  const both = await on();
  say("a second atom gets the line and the first keeps it", both.length === 2 && both[0].peak === both[1].peak);
  await shot("assign-both");
  await page.locator(".assign").getByRole("button", { name: w.equivalent }).click();
  await page.waitForTimeout(200);
  const equal = await on();
  say(
    "and both can be called equivalent",
    equal.length === 2 && equal.every(a => a.equivalent) && equal.some(a => a.label === own),
    equal.map(a => a.label).join(),
  );
  await page.keyboard.press("Escape");
}
await finish(browser);
