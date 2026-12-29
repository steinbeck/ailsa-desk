// Development only: operates threshold, signals, integrals, multiplets and assignment with mouse and keyboard on the example.
//   AILSA_DESK_PAGE=… node dev/check-signals.mjs <folder for pictures>
import { check, choose, drag, finish, lookAt, near, openExample, pixelOf, project, start } from "./operate.mjs";

const out = process.argv[2] ?? ".";
const { browser, page } = await start();
await openExample(page);
const spectra = Object.fromEntries((await project(page, "spectrum")).list.map(s => [s.label, s]));
const inPanel = name => page.locator(".workbench").getByRole("button", { name, exact: true });
const peaks = async () => (await project(page, "peak")).list;
const ranges = async () => (await project(page, "range")).list;
const plot = page.locator(".plot-area");
const rest = () => page.waitForTimeout(350);

const notice = async () =>
  (await page.locator(".notice-line").count()) && (await page.locator(".notice-line").first().innerText());
const clear = async (kind, command, name) => {
  await page.evaluate(
    async ({ kind, command, name }) => {
      const { run } = await import("/src/core/client.ts");
      const { useProject, allOf } = await import("/src/core/project.ts");
      await run(command, { [name]: allOf(useProject.getState().entities, kind).map(e => e.id) });
    },
    { kind, command, name },
  );
  await rest();
};

// Threshold in the 13C spectrum
const carbon = spectra["13C"].id;
await choose(page, "13C");
await page.getByRole("button", { name: "Details" }).click();
await plot.focus();
await page.keyboard.press("k");
await page.waitForSelector(".threshold circle", { state: "attached" });

// A click on the pixel a line is drawn on, in the whole spectrum: sixty points lie under it
const wanted = [199.95, 163.11, 142.8, 117.32, 107.2, 57.93, 47.54, 38.13, 30.73, 29.43, 28.54, 19.7, 17.83, 14.57];
const missed = [];
for (const at of wanted) {
  const known = (await peaks()).length;
  const [x, y] = await pixelOf(page, carbon, at);
  await page.mouse.click(Math.round(x), Math.round(y));
  await rest();
  const all = await peaks();
  if (all.length !== known + 1 || !near(all.at(-1).at[0], at, 0.06)) missed.push(`${at} → ${all.at(-1)?.at[0]}`);
}
check("a click on each of the 14 lines finds its top", missed.length === 0, missed.join());
await clear("peak", "peaks.remove", "peaks");
await page.mouse.click(...(await pixelOf(page, carbon, 185)));
await rest();
check("a click into the noise sets nothing and says so", (await peaks()).length === 0 && /noise/.test(await notice()));
await page.screenshot({ path: `${out}/click-noise.png` });
await page.keyboard.down("Shift");
await page.mouse.click(...(await pixelOf(page, carbon, 185)));
await page.keyboard.up("Shift");
await rest();
const quiet = await peaks();
check("with Shift it is set, with a note", quiet.length === 1 && /noise/.test(quiet[0].hint?.en), quiet[0]?.hint?.en);
await page.screenshot({ path: `${out}/click-shift.png` });
await clear("peak", "peaks.remove", "peaks");

// Double-click: one zoom step back in every tool, and no signal
const visible = () =>
  page.evaluate(async id => (await import("/src/spectrum/views.ts")).useViews.getState().seen[id]?.x ?? null, carbon);
await lookAt(page, carbon, [120, 100]);
await rest();
for (const [key, tool] of [
  ["k", "Peaks"],
  ["r", "Reference"],
  ["Escape", "Zoom"],
]) {
  await lookAt(page, carbon, [110, 105]);
  await plot.focus();
  await page.keyboard.press(key);
  await rest();
  await page.mouse.dblclick(...(await pixelOf(page, carbon, 107.2)));
  await page.waitForTimeout(500);
  const [seen, set, asked] = [await visible(), (await peaks()).length, await page.locator(".popover input").count()];
  check(`${tool}: a double-click goes one zoom step back`, seen?.[0] === 120 && set === 0 && asked === 0, `${seen}`);
}
await plot.focus();
await page.keyboard.press("k");
await page.mouse.click(...(await pixelOf(page, carbon, 107.2)));
await page.waitForTimeout(600);
check("a single click in the zoomed view still sets its signal", (await peaks()).length === 1);
await clear("peak", "peaks.remove", "peaks");
await page.keyboard.press("f");
await rest();

const count = async () =>
  Number((await page.locator(".threshold-handle text").textContent()).match(/(\d+) signals/)?.[1]);
const low = await count();
const line = await page.locator(".threshold-handle .threshold-reach").boundingBox();
await drag(page, [line.x + 200, line.y + line.height / 2], [line.x + 200, line.y + line.height / 2 - 40]);
const high = await count();
check("a higher threshold finds fewer signals", high < low && high > 0, `${low} → ${high}`);
check("looking is not picking", (await peaks()).length === 0);
await page.screenshot({ path: `${out}/threshold.png` });
await page.locator(".workbench").getByLabel("Threshold", { exact: true }).fill("8");
await page.keyboard.press("Enter");
await rest();
await plot.focus();
await page.keyboard.press("Enter");
await rest();
let list = await peaks();
check("Enter picks what was shown", list.length === low, `${list.length} signals`);
check("the solvent is recognised", list.filter(p => p.role === "solvent").length >= 3);

// Roles from the list, several at once
await page.locator(".signal-row", { hasText: "29.71" }).click();
await page.locator(".signal-row", { hasText: "77.22" }).click({ modifiers: ["Meta"] });
await inPanel("Impurity").click();
await rest();
list = await peaks();
check("two chosen signals became impurity in one step", list.filter(p => p.role === "impurity").length === 2);

// Context menu on a signal in the plot
await lookAt(page, carbon, [35, 25]);
await rest();
const target = list.find(p => near(p.at[0], 29.71, 0.03));
const label = page.locator(".peak-label", { hasText: target.at[0].toFixed(1) }).first();
await label.click({ button: "right" });
await page.waitForSelector(".menu");
await page.screenshot({ path: `${out}/signal-menu.png` });
await page.getByRole("menuitem", { name: "Artefact" }).click();
await rest();
check("the menu changes the role", (await peaks()).find(p => p.id === target.id).role === "artefact");

// Moving: by keyboard as one step, by mouse onto the next top
const strong = (await peaks()).find(p => near(p.at[0], 30.73, 0.03));
await page.locator(".signal-row", { hasText: "30.73" }).click();
await plot.focus();
const steps = (await project(page, "peak")).steps;
for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowRight");
await page.waitForTimeout(1100);
let moved = (await peaks()).find(p => p.id === strong.id);
const width = (await plot.boundingBox()).width - 2;
check(
  "five arrows move five pixels",
  near(strong.at[0] - moved.at[0], (5 * 10) / width, 0.002),
  (strong.at[0] - moved.at[0]).toFixed(4),
);
check("and are one step", (await project(page, "peak")).steps === steps + 1);
const grip = await page.locator('.peak-label[data-lit="true"] text').boundingBox();
const from = [grip.x + grip.width / 2, grip.y + grip.height / 2];
await drag(page, from, [from[0] - 6, from[1]]);
await rest();
moved = (await peaks()).find(p => p.id === strong.id);
check("dragged with the mouse it finds the top again", near(moved.at[0], strong.at[0], 0.01), moved.at[0].toFixed(3));
await page.keyboard.press("Delete");
await rest();
check("Delete removes it", !(await peaks()).some(p => p.id === strong.id));
await page.getByRole("button", { name: "Undo" }).click();
await rest();
check(
  "undo brings it back",
  (await peaks()).some(p => p.id === strong.id),
);

// Integrals: two methyl singlets, the furan protons
await choose(page, "1H");
const proton = spectra["1H"].id;
await plot.focus();
await page.keyboard.press("i");
await lookAt(page, proton, [1.3, 0.7]);
await rest();
const over = async (a, b) => {
  const [p, q] = [await pixelOf(page, proton, a), await pixelOf(page, proton, b)];
  await drag(page, p, q);
  await rest();
};
await over(1.12, 1.04);
await over(0.965, 0.9);
await over(0.89, 0.8);
let all = await ranges();
check(
  "dragging integrates",
  all.length === 3 && near(all[0].from, 1.12, 0.003),
  all.map(r => r.from.toFixed(3)).join(),
);
check(
  "without a scale there is no number of protons",
  all.every(r => r.protons === null),
);
const own = await page.evaluate(async id => {
  const { useProject } = await import("/src/core/project.ts");
  const { fetchSpectrum } = await import("/src/spectrum/data.ts");
  const { entities } = useProject.getState();
  const d = await fetchSpectrum(entities.get(id));
  const [axis] = d.axes;
  return [...entities.values()]
    .filter(e => e.type === "range")
    .map(r => {
      let sum = 0;
      d.values.forEach((v, i) => {
        const x = axis.first + i * axis.step;
        if (x <= r.from && x >= r.to) sum += v * Math.abs(axis.step);
      });
      return sum / r.area;
    });
}, proton);
check(
  "the area is the sum of the values",
  own.every(q => near(q, 1, 1e-4)),
  own.map(q => q.toFixed(6)).join(),
);
await page.locator(".integral-row").first().click();
await page.getByLabel("Protons", { exact: true }).fill("3");
await inPanel("Scale all").click();
await rest();
all = await ranges();
check(
  "one integral scales all",
  all[0].protons === 3 && all.every(r => near(r.protons, 3, 0.15)),
  all.map(r => r.protons).join(),
);
await page.screenshot({ path: `${out}/integrals.png` });

// A multiplet over an integral is that integral
await plot.focus();
await page.keyboard.press("j");
await over(0.892, 0.815);
all = await ranges();
check(
  "a multiplet over an integral makes no second one",
  all.length === 3 && all[2].multiplet?.pattern === "d" && near(all[2].protons, 3, 0.2),
  `${all.length}, ${JSON.stringify(all[2].multiplet)}, ${all[2].protons}`,
);
await plot.focus();
await page.keyboard.press("i");
await over(1.13, 1.03);
check("an integral over an integral is refused", (await ranges()).length === 3 && /already/.test(await notice()));
// The right limit in the middle of the second line
await plot.focus();
await page.keyboard.press("j");
await over(0.892, all[2].multiplet.shift - all[2].multiplet.couplings[0] / 600.26);
const cut = (await ranges())[2];
check(
  "limits that cut a line are named instead of a pattern",
  cut.multiplet.pattern === "m" && /middle of a line/.test(cut.multiplet.note?.en),
  cut.multiplet.note?.en,
);
await page.locator(".integral-row").nth(2).click();
await rest();
await page.screenshot({ path: `${out}/multiplet-cut.png` });
await over(0.89, 0.8);
await plot.focus();
await page.keyboard.press("i");
await rest();

// Limits by dragging the edge
const edge = await page.locator(".integral-edge").first().boundingBox();
const before = all[0].from;
await drag(page, [edge.x + 5, edge.y + 8], [edge.x - 15, edge.y + 8]);
await rest();
check("the limit follows the pointer", (await ranges())[0].from > before + 0.01, (await ranges())[0].from.toFixed(3));

// Multiplet: the furan doublet
await lookAt(page, proton, [7.4, 7.2]);
await plot.focus();
await page.keyboard.press("j");
await over(7.345, 7.285);
all = await ranges();
const furan = all.at(-1);
check(
  "the signal at 7.31 has 2.0 and 0.8 Hz",
  furan.multiplet?.pattern === "dd" &&
    near(furan.multiplet.couplings[0], 2, 0.3) &&
    near(furan.multiplet.couplings[1], 0.8, 0.3),
  JSON.stringify(furan.multiplet),
);
await page.getByLabel("Pattern", { exact: true }).fill("ddd");
await page.getByLabel("Coupling constants in Hz").fill("2,0 0,8 0,5");
await page.keyboard.press("Enter");
await rest();
const edited = (await ranges()).at(-1).multiplet;
check(
  "pattern and couplings can be typed",
  edited.pattern === "ddd" && edited.couplings.join() === "2,0.8,0.5",
  JSON.stringify(edited),
);
await page.screenshot({ path: `${out}/multiplet.png` });

// Assignment: signal first, then the atom in the list on the left; and through the offered atoms
await page.evaluate(async () => {
  const { run } = await import("/src/core/client.ts");
  await run("atoms.add", { element: "C", shift: 142.8, hydrogens: [1], hybrid: ["sp2"], proton_shifts: [] });
  await run("atoms.add", { element: "C", shift: 107.2, hydrogens: [1], hybrid: ["sp2"], proton_shifts: [6.64] });
});
await rest();
await plot.focus();
await page.keyboard.press("a");
await page.locator(".integral .integral-reach").last().click();
await page.waitForSelector(".assign");
await page.screenshot({ path: `${out}/assign.png` });
await page.locator(".atom-main", { hasText: "142.80" }).click();
await rest();
const atoms = (await project(page, "atom")).list;
const ch = atoms.find(a => a.shift === 142.8);
check(
  "a click on the atom assigns it",
  (await ranges()).at(-1).atoms.join() === ch.id && near(ch.proton_shifts[0], 7.31, 0.01),
  JSON.stringify(ch.proton_shifts),
);

// The other way round: atom first, then the signal
await choose(page, "13C");
await lookAt(page, carbon, [150, 100]);
await rest();
await page.locator(".atom-main", { hasText: "107.20" }).click();
await plot.focus();
await page.locator(".peak-label", { hasText: "107.2" }).click();
await rest();
const second = (await project(page, "atom")).list.find(a => near(a.shift, 107.2, 0.05));
const line107 = (await peaks()).find(p => near(p.at[0], 107.2, 0.05));
check("atom first, then its signal", second.peak === line107.id && second.shift === line107.at[0], second.shift);

// Cross-peaks: threshold is the lowest contour, roles in the list
await choose(page, "HSQC");
await plot.focus();
await page.keyboard.press("k");
await inPanel("Pick").click();
await page.waitForTimeout(700);
const cross = (await peaks()).filter(p => p.spectrum === spectra.HSQC.id);
check("cross-peaks are picked from the lowest contour on", cross.length >= 12, cross.length);
await page.screenshot({ path: `${out}/cross-peaks.png` });
// Without a mouse: a signal and an integral by typing
await choose(page, "DEPT-135");
await page.getByLabel("Add a signal at, ppm").fill("38,1");
await page.keyboard.press("Enter");
await rest();
const typed = (await peaks()).filter(p => p.spectrum === spectra["DEPT-135"].id);
check(
  "a typed signal goes to the next top",
  typed.length === 1 && near(typed[0].at[0], 38.13, 0.02),
  typed[0]?.at[0].toFixed(3),
);
await page.keyboard.press("Escape");
await choose(page, "1H");
await page.getByRole("tab", { name: "Integrals" }).click();
await page.locator(".atom-main").first().click();
await page.getByLabel("From, ppm").fill("6.70");
await page.getByLabel("To, ppm").fill("6.58");
await page.keyboard.press("Enter");
await rest();
check(
  "a typed integral takes the scale of the others",
  near((await ranges()).at(-1).protons, 1, 0.15),
  (await ranges()).at(-1).protons,
);
await finish(browser);
