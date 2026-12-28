// Development only: operates processing, versions, referencing and slices with mouse and keyboard on the example and checks
// what comes of it.  AILSA_DESK_PAGE=… node dev/check-processing.mjs <folder for pictures>
import { check, choose, drag, finish, lookAt, near, openExample, pixelOf, project, start } from "./operate.mjs";

const out = process.argv[2] ?? ".";
const { browser, page } = await start();
await openExample(page);
const spectra = Object.fromEntries((await project(page, "spectrum")).list.map(s => [s.label, s]));
const field = name => page.locator(".workbench").getByLabel(name, { exact: true });
const press = name => page.locator(".workbench").getByRole("button", { name, exact: true }).click();
const bench = () =>
  page.evaluate(async () => {
    const { data, recipe, touched, lines } = (await import("/src/spectrum/bench.ts")).useBench.getState();
    return { recipe, touched, lines: lines.length, low: data?.low, high: data?.high };
  });

await choose(page, "1H");
await page.getByRole("button", { name: "Details" }).click();
await page.getByRole("tab", { name: "Processing" }).click();
await page.waitForSelector(".pivot-line", { state: "attached" });
const { steps } = await project(page, "spectrum");

// PH0 by dragging its name
const dial = await page.locator(".dial-name", { hasText: "PH0" }).boundingBox();
const before = await bench();
await drag(page, [dial.x + 30, dial.y + 12], [dial.x + 90, dial.y + 12]);
let now = await bench();
check("60 pixels turn PH0 by 30 degrees", near(now.recipe.dims[0].phase0 - before.recipe.dims[0].phase0, 30, 0.01));
check("the preview has signals pointing down", now.low < -0.05 * now.high, `${(now.low / now.high).toFixed(2)}`);
await page.screenshot({ path: `${out}/processing-1h.png` });

// The pivot moves without changing the spectrum
const pivot = await page.locator(".pivot-line").boundingBox();
const phases = r => [r.phase0 - r.phase1 * r.pivot, r.phase1];
await drag(page, [pivot.x, pivot.y + 100], [pivot.x - 120, pivot.y + 100]);
const moved = await bench();
check("the pivot follows the pointer", moved.recipe.dims[0].pivot < now.recipe.dims[0].pivot - 0.2);
const same = (a, b) => near(((a - b + 540) % 360) - 180, 0, 1e-6);
check("moving the pivot leaves the phase", same(phases(moved.recipe.dims[0])[0], phases(now.recipe.dims[0])[0]));

// The keyboard does the same
await field("PH1").focus();
await page.keyboard.press("Shift+ArrowUp");
now = await bench();
check("Shift and arrow turn PH1 by 10", near(now.recipe.dims[0].phase1 - moved.recipe.dims[0].phase1, 10, 1e-6));
await field("PH0").fill("12,5");
await page.keyboard.press("Enter");
check("a comma counts as a decimal point", (await bench()).recipe.dims[0].phase0 === 12.5);
await page.waitForTimeout(200);
await press("Automatic");
await page.waitForFunction(() => !document.querySelector(".workbench [aria-busy]"));
await page.waitForTimeout(600);
now = await bench();
check("automatic phase: nothing points down", now.low > -0.03 * now.high, `${(now.low / now.high).toFixed(3)}`);
check("so far no step was recorded", (await project(page, "spectrum")).steps === steps);

await press("Apply");
await page.waitForTimeout(500);
let state = await project(page, "spectrum");
let proton = state.list.find(s => s.label === "1H");
check("applying is one step", state.steps === steps + 1, state.last);
check("the own version is in use", proton.versions[proton.shown].part === "own");
check("no preview any more", (await page.locator(".plot-frame[data-preview]").count()) === 0);
await page.locator(".radio", { hasText: "From the spectrometer" }).click();
await page.waitForTimeout(400);
proton = (await project(page, "spectrum")).list.find(s => s.label === "1H");
check("the vendor's version is back", proton.versions[proton.shown].part === "pdata/1");

// Window on the recorded signal
await page.locator(".workbench .choose-button").first().click();
await page.getByRole("option", { name: "Gaussian" }).click();
await field("Maximum at").fill("0.4");
await page.keyboard.press("Enter");
await page.waitForTimeout(200);
const window_ = await page.evaluate(async () => {
  const { signal } = (await import("/src/spectrum/bench.ts")).useBench.getState();
  const w = [...signal.window];
  return { top: w.indexOf(Math.max(...w)) / (w.length - 1), delay: signal.delay / signal.seconds };
});
check("the Gaussian has its maximum at 0.4", near((window_.top - window_.delay) / (1 - window_.delay), 0.4, 0.01));
await press("Discard");
check("discarding ends the preview", !(await bench()).touched);

// Referencing: residual chloroform to 7.26
await choose(page, "1H");
await lookAt(page, spectra["1H"].id, [7.4, 7.1]);
await page.locator(".plot-area").focus();
await page.keyboard.press("r");
await page.mouse.click(...(await pixelOf(page, spectra["1H"].id, 7.253)));
await page.waitForSelector(".reference-axis");
await page.screenshot({ path: `${out}/reference.png` });
check("the solvent of the sample is offered", (await page.getByRole("button", { name: "CDCl3 7.26" }).count()) === 1);
await page.getByLabel("Shift it should have, ¹H").fill("7.30");
await page.getByRole("button", { name: "Set", exact: true }).click();
await page.waitForTimeout(400);
state = await project(page, "spectrum");
const by = state.list.map(s => s.reference.map(r => r.toFixed(4)).join("/"));
const wanted = state.list[0].reference[0].toFixed(4);
check("the signal now lies at 7.30", near(state.list[0].reference[0], 0.04, 0.001), wanted);
check(
  "all 1H axes moved alike, no 13C axis",
  by.join() === [wanted, "0.0000", "0.0000", `${wanted}/${wanted}`, `0.0000/${wanted}`, `0.0000/${wanted}`].join(),
  by.join(),
);
await page.keyboard.press("Escape");

// Slices through the HMBC: the row equals the row of the matrix
await choose(page, "HMBC");
await page.locator(".plot-area").focus();
await page.keyboard.press("s");
await page.mouse.click(...(await pixelOf(page, spectra.HMBC.id, 2.66, 163.1)));
await page.waitForTimeout(300);
await page.screenshot({ path: `${out}/slice.png` });
const slice = await page.evaluate(async id => {
  const { useViews } = await import("/src/spectrum/views.ts");
  const { fetchSpectrum } = await import("/src/spectrum/data.ts");
  const { sliceOf } = await import("/src/spectrum/SliceTrace.tsx");
  const { useProject } = await import("/src/core/project.ts");
  const data = await fetchSpectrum(useProject.getState().entities.get(id));
  const at = useViews.getState().slice[id];
  const got = sliceOf(data, "x", at[0]);
  const n = data.axes[1].size;
  const row = Math.round((at[0] - data.axes[0].first) / data.axes[0].step);
  return { equal: got.values.every((v, i) => v === data.values[row * n + i]), at: got.at };
}, spectra.HMBC.id);
check("the slice is the row of the matrix", slice.equal && near(slice.at, 163.1, 1), slice.at.toFixed(1));
check(
  "its position is written beside it",
  (await page.locator(".slice-top .slice-name").textContent()).includes(slice.at.toFixed(1)),
);

await page.locator(".plot-area").focus();
await page.keyboard.press("ArrowUp");
await page.waitForTimeout(200);
const above = await page.locator(".slice-top .slice-name").textContent();
check("an arrow goes to the next row", near(Number(above.match(/[\d.]+$/)[0]) - slice.at, 0.87, 0.06), above);
// What the evaluation by hand saw: at 163.1 two lines of the AB pair answer, at 57.9 a hump between them
await lookAt(page, spectra.HMBC.id, [2.95, 2.5], [170, 155]);
await page.mouse.click(...(await pixelOf(page, spectra.HMBC.id, 2.66, 163.1)));
await page.waitForTimeout(300);
await page.screenshot({ path: `${out}/slice-163.png` });
await lookAt(page, spectra.HMBC.id, [2.95, 2.5], [65, 50]);
await page.waitForTimeout(200);
await page.locator(".slice-name button").click();
await page.mouse.click(...(await pixelOf(page, spectra.HMBC.id, 2.66, 57.9)));
await page.waitForTimeout(300);
await page.screenshot({ path: `${out}/slice-58.png` });

// Phasing a 2D spectrum by several lines
await choose(page, "HSQC");
await page.waitForSelector(".phase-line");
await page.waitForTimeout(500);
now = await bench();
check("lines through strong signals are proposed", now.lines >= 4, now.lines);
await page
  .getByRole("radio", { name: /F1/ })
  .or(page.getByRole("button", { name: /F1/ }))
  .first()
  .click();
await page.waitForTimeout(300);
await page.screenshot({ path: `${out}/processing-hsqc-f1.png` });
await finish(browser);
