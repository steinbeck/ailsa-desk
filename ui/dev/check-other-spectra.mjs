// Development only: mass, infrared and UV spectra with mouse and keyboard.  AILSA_DESK_PAGE=… node dev/check-other-spectra.mjs
// <folder for pictures> [folder with further files to look at]
import { readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { check, finish, near, project, start } from "./operate.mjs";

const out = process.argv[2] ?? ".";
const more = process.argv[3];
const samples = resolve("../crates/spectro-io/tests/data");
const { browser, page } = await start();
const rest = (ms = 350) => page.waitForTimeout(ms);
const open = async path => {
  const said = await page.evaluate(async path => {
    const { run } = await import("/src/core/client.ts");
    try {
      return (await run("data.import", { paths: [path] })).text.en;
    } catch (error) {
      return `refused: ${error.message}`;
    }
  }, path);
  await rest();
  return said;
};
const peaks = async () => (await project(page, "peak")).list;
await page.getByRole("button", { name: "Start without spectra" }).click();
await page.waitForSelector(".frame");

// Mass spectrum: made-up caffeine, single spectra of the run
await open(join(samples, "mzml/made-up-plain/plain.mzML"));
await page.locator(".chip", { hasText: /^MS$/ }).click();
await page.getByRole("button", { name: "Details" }).click();
await rest();
const plot = page.locator(".plot-area").first();
const box = await plot.boundingBox();
await page.getByRole("tab", { name: "Run" }).click();
await rest();
check("the run lists its six spectra and the sum", (await page.locator(".workbench .signal-row").count()) === 7);
await page.locator(".workbench .signal-row", { hasText: "fragments of 195.0877" }).click();
await rest();
let ms = (await project(page, "spectrum")).list.find(s => s.kind === "mass_spectrum");
check("one of them can be shown", ms.versions[ms.shown].part === "spectrum 4");
await page.screenshot({ path: `${out}/ms-fragments.png` });
await page.locator(".workbench .signal-row", { hasText: "Sum" }).click();
await rest();

// Marking by click takes the line under the pointer
await plot.focus();
await page.keyboard.press("k");
await rest();
ms = (await project(page, "spectrum")).list.find(s => s.kind === "mass_spectrum");
const [first, last] = [ms.axes[0].first, ms.axes[0].last];
const step = (last - first) / (ms.axes[0].size - 1);
const x = box.x + 1 + ((195.0877 - (first - step / 2)) / (last - first + step)) * (box.width - 2);
await page.mouse.click(x + 2, box.y + box.height * 0.6);
await rest();
let list = await peaks();
check("a click marks the peak beside it", list.length === 1 && near(list[0].at[0], 195.0877, 0.0002), list[0]?.at[0]);
check("m/z is written with four digits", (await page.locator(".peak-label text").textContent()) === "195.0877");

// Formula from this mass
await page.locator(".peak-label").first().click({ button: "right" });
await page.getByRole("menuitem", { name: "Formula from this mass" }).click();
await page.waitForSelector(".formula-row");
await rest();
const rows = await page.locator(".formula-row").allTextContents();
check(
  "caffeine is among the formulas",
  rows.some(r => r.startsWith("C₈H₁₀N₄O₂")),
  `${rows.length} formulas`,
);
await page.screenshot({ path: `${out}/formula.png` });
await page.locator(".formula-row", { hasText: "C₈H₁₀N₄O₂" }).click();
await page.getByRole("button", { name: "Take over" }).click();
await rest(600);
const sample = await page.evaluate(async () => {
  const { useProject } = await import("/src/core/project.ts");
  return useProject.getState().entities.get("sample");
});
check(
  "formula and mass are taken over",
  sample.formula === "C8H10N4O2" && near(sample.exact_mass.mz, 195.0877, 1e-4),
  JSON.stringify(sample.exact_mass),
);
check("the mass now is a hint", /\[M\+H\]\+ of C8H10N4O2/.test(await page.locator(".hints").innerText()));

// Infrared: wavenumbers fall to the right, bands point down
await open(join(samples, "jcamp/infrared/ir.dx"));
await page.locator(".chip", { hasText: /^IR$/ }).click();
await rest(500);
const ticks = await page
  .locator(".plot-bottom .axis text")
  .evaluateAll(l => l.map(e => [Number(e.getAttribute("x")), Number(e.textContent)]));
const values = ticks.filter(t => Number.isFinite(t[1])).sort((a, b) => a[0] - b[0]);
check(
  "wavenumbers fall from left to right",
  values.length > 2 && values.every((v, i) => i === 0 || v[1] < values[i - 1][1]),
  values.map(v => v[1]).join(" "),
);
await plot.focus();
await page.keyboard.press("k");
await rest();
await page.keyboard.press("Enter");
await rest();
list = (await peaks()).filter(p => p.at[0] > 400);
check("bands are found", list.length > 0, list.map(p => p.at[0].toFixed(0)).join(" "));
check("tools for NMR are out of the way", (await page.getByRole("radio", { name: "Integral" }).count()) === 0);
await page.screenshot({ path: `${out}/ir.png` });

if (more) {
  for (const folder of readdirSync(more).filter(f => /^(ir-|mzml-|thermal)/.test(f))) {
    for (const file of readdirSync(join(more, folder))) {
      const before = (await project(page, "spectrum")).list.length;
      const said = await open(join(more, folder, file));
      const now = (await project(page, "spectrum")).list;
      console.log(`       ${folder}/${file}: ${said}`);
      for (const s of now.slice(before)) {
        await page.locator(".chip", { hasText: s.label }).last().click();
        await rest(500);
        await page.screenshot({ path: `${out}/other-${folder}-${file.replace(/\W+/g, "_")}-${s.id}.png` });
      }
    }
  }
}
await finish(browser);
