// Development only: overlay, stacking, resolution, crosshair, measuring and every way of moving around, with mouse, wheel and
// keyboard on the example.   AILSA_DESK_PAGE=… node dev/check-views.mjs <folder for pictures>
import { check, choose, drag, finish, lookAt, near, openExample, pixelOf, project, start } from "./operate.mjs";

const out = process.argv[2] ?? ".";
const { browser, page } = await start();
await openExample(page);
const spectra = Object.fromEntries((await project(page, "spectrum")).list.map(s => [s.label, s]));
const views = () => page.evaluate(async () => (await import("/src/spectrum/views.ts")).useViews.getState());
const plot = page.locator(".plot-area").first();
const rest = (ms = 250) => page.waitForTimeout(ms);
const span = async label => (await views()).seen[spectra[label].id];
const add = name => page.locator(".chip", { hasText: new RegExp(`^${name}$`) }).click({ modifiers: ["Meta"] });

// Moving around in 1D
await choose(page, "1H");
const proton = spectra["1H"].id;
let box = await plot.boundingBox();
const middle = [box.x + box.width / 2, box.y + box.height / 2];
await page.mouse.move(...middle);
await page.mouse.wheel(0, -240);
await rest();
check("wheel: intensity", (await views()).level[proton] > 1.5, (await views()).level[proton]?.toFixed(2));
check("wheel does not zoom", (await span("1H")) === undefined);
await page.keyboard.down("Control");
await page.mouse.wheel(0, -240);
await page.keyboard.up("Control");
await rest();
const at = await pixelOf(page, proton, 4);
let seen = await span("1H");
check(
  "Ctrl + wheel: zoom at the pointer",
  Math.abs(seen.x[1] - seen.x[0]) < 8 && near(at[0], middle[0], 2),
  at[0].toFixed(1),
);
await plot.focus();
await page.keyboard.press("f");
await drag(page, [box.x + 100, middle[1]], [box.x + 200, middle[1]]);
seen = await span("1H");
check("drag: zoom into the range", near(Math.abs(seen.x[1] - seen.x[0]), 10 * (100 / (box.width - 2)), 0.05));
await page.mouse.dblclick(...middle);
await rest();
check(
  "double-click: one step back",
  (await span("1H")) === undefined || Math.abs((await span("1H")).x[1] - (await span("1H")).x[0]) > 9,
);
await lookAt(page, proton, [3, 1]);
await rest();
await drag(page, middle, [middle[0] + 100, middle[1]], { button: "right" });
seen = await span("1H");
check("drag with the right button: pan", near(seen.x[0], 3 + (2 * 100) / (box.width - 2), 0.01), seen.x[0].toFixed(3));
await drag(page, middle, [middle[0] - 100, middle[1]], { hold: "Space" });
check("space + drag: pan", near((await span("1H")).x[0], 3, 0.01));
await plot.focus();
await page.keyboard.press("ArrowRight");
check("arrow: pan", near((await span("1H")).x[0], 3 - 0.24, 0.01));
await page.mouse.move(middle[0], box.y + box.height + 12);
await page.mouse.wheel(0, -240);
await rest();
seen = await span("1H");
check("wheel over the axis: zoom", Math.abs(seen.x[1] - seen.x[0]) < 1.5);

// Distance: the two lines of the AB pair at 2.85 are 18.3 Hz apart (evaluation by hand)
await lookAt(page, proton, [2.95, 2.75]);
await rest();
const [a, b] = [await pixelOf(page, proton, 2.885), await pixelOf(page, proton, 2.824)];
await drag(page, a, b, { hold: "Alt" });
const text = await page.locator(".measure text").textContent();
check("Alt + drag measures", near(Number(text.match(/([\d.]+) Hz/)[1]), 18.3, 0.8), text);
check("and does not zoom", near((await span("1H")).x[0], 2.95, 1e-6));

// Letters off
await page.evaluate(async () => (await import("/src/core/preferences.ts")).setPreferences({ letter_keys: false }));
await plot.focus();
await page.keyboard.press("k");
check("letters can be switched off", (await views()).tool === "zoom");
await page.evaluate(async () =>
  (await import("/src/core/preferences.ts")).setPreferences({ letter_keys: true, wheel: "zoom" }),
);
await page.mouse.move(...middle);
const before = (await views()).level[proton];
await page.mouse.wheel(0, -120);
await rest();
seen = await span("1H");
check(
  "like CcpNmr: the wheel zooms",
  Math.abs(seen.x[1] - seen.x[0]) < 0.19 && (await views()).level[proton] === before,
);
await page.keyboard.down("Shift");
await page.mouse.wheel(0, -120);
await page.keyboard.up("Shift");
await rest();
check("like CcpNmr: Shift + wheel changes the intensity", (await views()).level[proton] > before * 1.1);
await page.evaluate(async () => (await import("/src/core/preferences.ts")).setPreferences({ wheel: "level" }));

// Overlay and stack of three spectra
await choose(page, "13C");
await add("DEPT-135");
await rest(500);
check("two spectra stand side by side", (await page.locator(".plot-frame").count()) === 2);
await page.locator(".spectra-bar .choose-button").click();
await page.getByRole("option", { name: "On top of each other" }).click();
await rest(500);
check("on top of each other they share a picture", (await page.locator(".plot-frame").count()) === 1);
const strokes = await page
  .locator(".legend path")
  .evaluateAll(l => l.map(e => e.getAttribute("stroke-dasharray") ?? "solid"));
check("each has its own kind of line", new Set(strokes).size === 2, strokes.join(" | "));
await page.screenshot({ path: `${out}/overlay.png` });
await page.locator(".spectra-bar .choose-button").click();
await page.getByRole("option", { name: "Stacked" }).click();
await rest(500);
await lookAt(page, spectra["13C"].id, [60, 10]);
await rest(400);
await page.screenshot({ path: `${out}/stacked.png` });
check("stacked, each is named at its line", (await page.locator(".slot-name text").allTextContents()).length === 1);
await page.locator(".legend-entry", { hasText: "13C" }).click();
await rest(300);
check("the part shown stays when another one is chosen", near((await span("13C")).x[0], 60, 1e-6));

// Four 13C spectra, the example opened a second time: each still has a line and a name of its own
await page.evaluate(async () => (await import("/src/core/client.ts")).request("example.open"));
await page.waitForSelector('.chip:text-is("13C (2)")');
await choose(page, "13C");
for (const name of ["DEPT-135", "13C (2)", "DEPT-135 (2)"])
  await page.locator(`.chip:text-is("${name}")`).click({ modifiers: ["Meta"] });
for (const [how, name] of [
  ["On top of each other", "overlay-four"],
  ["Stacked", "stacked-four"],
]) {
  await page.locator(".spectra-bar .choose-button").click();
  await page.getByRole("option", { name: how }).click();
  await rest(700);
  const lines = await page
    .locator(".legend path")
    .evaluateAll(l => l.map(e => e.getAttribute("stroke-dasharray") || "solid"));
  const names = await page.locator(".legend-entry").allTextContents();
  check(
    `four spectra, ${how.toLowerCase()}: lines and names all differ`,
    new Set(lines).size === 4 && new Set(names).size === 4 && (await page.locator(".plot-frame").count()) === 1,
    lines.join(" | "),
  );
  await page.screenshot({ path: `${out}/${name}.png` });
}
// The same measurement twice: its line at 17.83 ppm has to be equally high in both slots, or heights cannot be compared
const uppermost = (await project(page, "spectrum")).list.find(s => s.label === "DEPT-135 (2)");
await lookAt(page, uppermost.id, [60, 10]);
const [across] = await pixelOf(page, uppermost.id, 17.83);
const heights = await page.evaluate(across => {
  const canvas = document.querySelector(".plot-1d canvas");
  const box = canvas.getBoundingClientRect();
  const [sx, sy] = [canvas.width / box.width, canvas.height / box.height];
  const x = Math.round((across - box.left) * sx);
  const names = [...document.querySelectorAll(".slot-name")];
  const starts = [0, ...names.map(n => n.transform.baseVal.consolidate().matrix.f), box.height];
  const { data, width } = canvas.getContext("2d").getImageData(x - 3, 0, 7, canvas.height);
  return starts.slice(0, -1).map((from, i) => {
    const rows = [];
    for (let y = Math.ceil(from * sy) + 1; y < starts[i + 1] * sy - 1; y++)
      for (let c = 0; c < width; c++) if (data[(y * width + c) * 4 + 3] > 60) rows.push(y);
    return (Math.max(...rows) - Math.min(...rows)) / sy;
  });
}, across);
check(
  "stacked, the same line is equally high in every slot",
  near(heights[0], heights[2], 2),
  heights.map(h => h.toFixed(0)).join(", "),
);

// Two maps on top of each other: HSQC over HMBC
await choose(page, "HMBC");
await add("HSQC");
await page.locator(".spectra-bar .choose-button").click();
await page.getByRole("option", { name: "On top of each other" }).click();
await rest(700);
await lookAt(page, spectra.HMBC.id, [3.2, 0.4], [70, 5]);
await rest(600);
await page.screenshot({ path: `${out}/overlay-2d.png` });
check("the second map lies below as areas", (await page.locator("canvas[data-areas]").count()) === 1);

// Resolution to scale
await page.locator(".spectra-bar .choose-button").click();
await page.getByRole("option", { name: "Side by side" }).click();
await choose(page, "HMBC");
await page.evaluate(async () => {
  const { run } = await import("/src/core/client.ts");
  for (const shift of [30.73, 29.43, 28.54, 19.7])
    await run("atoms.add", { element: "C", shift, hydrogens: [2], hybrid: ["sp3"], proton_shifts: [] });
});
await lookAt(page, spectra.HMBC.id, [3.2, 0.4], [45, 10]);
await rest(500);
box = await plot.boundingBox();
const bar = await page.locator(".resolution > g rect:not(.resolution-reach)").first().boundingBox();
check(
  "the bar is as tall as 1.74 ppm",
  near((bar.height / (box.height - 2)) * 35, 1.737, 0.08),
  ((bar.height / (box.height - 2)) * 35).toFixed(3),
);
const close = await page.locator(".too-close title").allTextContents();
check("three CH2 closer than that are pointed out", close.length === 2, close[0]);
await page.screenshot({ path: `${out}/resolution.png` });

// What the panel says about it, and a corrected kind of experiment
await page.getByRole("button", { name: "Details" }).click();
await page.getByRole("tab", { name: "About" }).click();
await rest(400);
const about = await page.locator(".workbench").innerText();
check(
  "measured and drawn points stand side by side",
  /¹³C: 128 points measured, 1\.74 ppm apart; 256 drawn/.test(about),
);
await page.screenshot({ path: `${out}/about.png` });
await page.locator(".workbench .choose-button").click();
await page.getByRole("option", { name: "HSQC-TOCSY" }).click();
await rest(400);
const corrected = (await project(page, "spectrum")).list.find(s => s.id === spectra.HMBC.id);
check(
  "the kind of experiment can be corrected",
  corrected.kind === "hsqc_tocsy" && corrected.kind_origin.from === "human",
  corrected.label,
);
await page.getByRole("button", { name: "Undo" }).click();
await rest(400);
await page.getByRole("button", { name: "Details" }).click();

// Height of the 1D trace by the wheel above it; crosshair kinds
await page.mouse.move(box.x + box.width / 2, box.y - 20);
await page.mouse.wheel(0, -240);
await rest();
check("wheel over the trace: its height", (await views()).traceGain[`${spectra.HMBC.id} top`] > 1.5);
await choose(page, "COSY");
await plot.focus();
box = await plot.boundingBox();
await page.mouse.move(box.x + box.width * 0.7, box.y + box.height * 0.4);
await rest();
const lines = () => page.locator(".crosshair > g").evaluateAll(l => l.filter(e => e.style.display !== "none").length);
check("the COSY has a line for each axis", (await lines()) === 2);
await page.keyboard.press("c");
await page.mouse.move(box.x + box.width * 0.7, box.y + box.height * 0.41);
await rest();
check("C: mirrored at the diagonal", (await lines()) === 4);
await page.screenshot({ path: `${out}/crosshair.png` });
await page.keyboard.press("c");
check("C again: off", (await page.locator(".crosshair").count()) === 0);
await page.keyboard.press("c");

// Frames per second while the contour level and the zoom change
// Without a mouse: nearer, and a region chosen with the keys, taken by whatever tool is in hand
const keys = async (...list) => {
  for (const key of list) await page.keyboard.press(key);
  await rest();
};
const wide = async label => Math.abs((await span(label)).x[1] - (await span(label)).x[0]);
await choose(page, "13C");
await plot.focus();
await keys("Escape", "f", "b", ...Array(3).fill("Shift+ArrowRight"), "Enter", ...Array(2).fill("Shift+ArrowRight"));
check("B: a line says where it stands", /–.*Enter/s.test(await page.locator(".region-words").innerText()));
await keys("Enter");
const region = await wide("13C");
check("B, Enter, Enter: enlarged", region > 10 && region < 60, region.toFixed(1));
await keys("z");
check("Z: half of it", near(await wide("13C"), region / 2, 0.5));
await keys("Shift+Z");
check("Shift + Z: back out", near(await wide("13C"), region, 0.5));
await keys("f", "k", "b", ...Array(9).fill("Shift+ArrowLeft"), "Enter", ...Array(12).fill("Shift+ArrowRight"), "Enter");
await rest(700);
const picked = (await project(page, "peak")).list.filter(p => p.spectrum === spectra["13C"].id).length;
check("B with the peak tool: picks above the lower edge", picked > 8, picked);
await keys("b", "Escape");
check(
  "Esc ends the choice and leaves the tool",
  (await page.locator(".region-words").count()) === 0 && (await views()).tool === "peak",
);
await keys("Escape");
await choose(page, "HMBC");
await plot.focus();
await keys("b", "Enter", ...Array(2).fill("Shift+ArrowRight"), ...Array(2).fill("Shift+ArrowDown"), "Enter");
seen = await span("HMBC");
check("B in a map: both directions", (await wide("HMBC")) < 3 && Math.abs(seen.y[1] - seen.y[0]) < 80);
await keys("b", "Tab");
check("B ends when the focus goes elsewhere", (await page.locator(".region-words").count()) === 0);
const level = page.locator(".plot-level input").first();
const spoken = await level.getAttribute("aria-valuetext");
await level.focus();
await keys("ArrowRight", "ArrowRight");
const louder = await level.getAttribute("aria-valuetext");
check("the slider is read as whole multiples", /^from \d+ × noise$/.test(louder) && louder !== spoken, louder);
await page.keyboard.press("Escape");

const frames = async (name, act) => {
  await page.evaluate(() => {
    window.frames_ = [];
    let last = performance.now();
    const go = t => {
      window.frames_.push(t - last);
      last = t;
      if (window.frames_ !== null && !window.stop_) requestAnimationFrame(go);
    };
    window.stop_ = false;
    requestAnimationFrame(go);
  });
  const until = Date.now() + 2000;
  for (let i = 0; Date.now() < until; i++) await act(i);
  const list = await page.evaluate(() => {
    window.stop_ = true;
    return window.frames_.slice(3).sort((a, b) => a - b);
  });
  const p95 = list[Math.floor(list.length * 0.95)];
  check(
    `${name}: 95 % of the frames within 34 ms`,
    p95 < 34,
    `median ${list[list.length >> 1].toFixed(1)}, 95 % ${p95.toFixed(1)} ms`,
  );
};
await choose(page, "HMBC");
box = await plot.boundingBox();
await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
await frames("contour level by wheel", i => page.mouse.wheel(0, i % 40 < 20 ? 40 : -40));
await page.keyboard.down("Control");
await frames("zoom by wheel", i => page.mouse.wheel(0, i % 40 < 20 ? -40 : 40));
await page.keyboard.up("Control");
await finish(browser);
