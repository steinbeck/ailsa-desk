// Development only: spectra saved as pictures, from the header, the search for actions and the menu of the report. What is in the
// file is compared with what the stage shows.   AILSA_DESK_PAGE=… node dev/check-pictures.mjs <folder> [light|dark] [en-GB|de-DE]
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { check, choose, finish, near, openExample, start } from "./operate.mjs";

const [out, scheme = "light", locale = "en-GB"] = process.argv.slice(2);
const german = locale.startsWith("de");
const say = (en, de) => (german ? de : en);
const { browser, page } = await start({ scheme, locale, ratio: 2 });
let wanted = "";
let suggested = "";
// Outside of the app a question stands in for the save dialog of the system.
page.on("dialog", dialog => {
  suggested = dialog.defaultValue();
  void (wanted ? dialog.accept(join(out, wanted)) : dialog.dismiss());
});
/** Saves under a name and returns the content. */
async function saved(name, act) {
  wanted = name;
  await act();
  for (let i = 0; i < 100 && !existsSync(join(out, name)); i++) await page.waitForTimeout(100);
  await page.waitForTimeout(200);
  check(`${name} is written`, existsSync(join(out, name)), suggested);
  return existsSync(join(out, name)) ? readFileSync(join(out, name)) : Buffer.alloc(0);
}
const seen = label =>
  page.evaluate(async label => {
    const { useViews } = await import("/src/spectrum/views.ts");
    const { useProject, allOf } = await import("/src/core/project.ts");
    const id = allOf(useProject.getState().entities, "spectrum").find(s => s.label === label)?.id;
    const { seen, level } = useViews.getState();
    return { view: seen[id] ?? null, level: level[id] ?? null };
  }, label);
/** The numbers of the line above the picture. */
const said = svg => {
  const words = svg
    .toString()
    .replace(/<[^>]+>/g, " ")
    .replaceAll("−", "-");
  return [...words.matchAll(/(-?[\d.]+) (?:to|bis) (-?[\d.]+)/g)].map(m => [Number(m[1]), Number(m[2])]);
};
const head = label => page.locator(".plot-frame", { has: page.getByRole("heading", { name: label, exact: true }) });
const button = label => head(label).getByRole("button", { name: say("Picture…", "Bild…") });

await openExample(page);
await page
  .getByRole("button", { name: say("Leave the tour", "Tour verlassen") })
  .click()
  .catch(() => {});
// A map, enlarged with the mouse and with fewer contours.
await choose(page, "HMBC");
const plot = page.locator('.plot-frame[aria-label="HMBC"] .plot-area');
const box = await plot.boundingBox();
await page.mouse.move(box.x + box.width * 0.55, box.y + box.height * 0.5);
await page.mouse.down();
await page.mouse.move(box.x + box.width * 0.95, box.y + box.height * 0.9, { steps: 8 });
await page.mouse.up();
await page.waitForTimeout(500);
await head("HMBC").getByRole("button", { name: "×2" }).click();
await page.waitForTimeout(500);
const { view, level } = await seen("HMBC");
check("the stage shows a section", view !== null && level !== null, JSON.stringify(view));
await page.screenshot({ path: `${out}/stage-hmbc-${german ? "de" : "en"}-${scheme}.png` });
const map = await saved("hmbc.svg", () => button("HMBC").click());
const [c, h] = said(map);
const same = (a, b, by) => a && b && near(a[0], b[0], by) && near(a[1], b[1], by);
check(
  "the picture shows the section of the stage",
  same(c, view.y, 0.06) && same(h, view.x, 0.006),
  JSON.stringify([c, h]),
);
const from = /(?:from|ab) (\d+) ×/.exec(map.toString().replace(/<[^>]+>/g, " "))?.[1];
check("the contours start where the stage has them", Number(from) === Math.round(level), `${from}, ${level}`);
check("the name of the spectrum is suggested", /HMBC\.svg$/.test(suggested), suggested);
const png = await saved("hmbc.png", () => button("HMBC").click());
const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
check("the PNG is large enough for print", Math.max(width, height) === 3000, `${width} × ${height}`);
check(
  "it has the shape of the stage",
  near(height / width, (await plot.boundingBox()).height / box.width, 0.15),
  (height / width).toFixed(2),
);

// Two traces with the same axis, found by the search for actions.
await choose(page, "13C");
await page.locator(".chip", { hasText: /^DEPT-135$/ }).click({ modifiers: ["ControlOrMeta"] });
await page.waitForTimeout(600);
await page.keyboard.press("ControlOrMeta+k");
await page.locator(".search-input").fill(say("picture carbon", "Bild 13C"));
await page.waitForTimeout(300);
await page.screenshot({ path: `${out}/search-${german ? "de" : "en"}-${scheme}.png` });
const found = await page.locator(".search-inside").innerText();
check("the search for actions knows pictures", found.includes(say("Picture of 13C", "Bild von 13C")), found);
await page.locator(".search-input").fill(say("picture", "Bild"));
await page.waitForTimeout(300);
const names = (await page.locator(".search-inside").innerText()).split("\n").filter(l => l.includes("(SVG, PNG)…"));
check("each spectrum is offered once", names.length === new Set(names).size && names.length >= 6, names.join(" | "));
await page.keyboard.press("Escape");
const one = await saved("carbon.svg", () => button("13C").click());
check("a trace is drawn", /<path/.test(one.toString()) && /13|¹³C/.test(one.toString()));

// Magnified: a line that is whole on the stage is whole in the picture, and one that is cut off is cut off there.
await page.evaluate(async () => {
  const views = await import("/src/spectrum/views.ts");
  views.arrange("stacked");
  views.look(views.useViews.getState().shown[0], { x: [160, 5], y: null });
  views.setLevel(views.useViews.getState().active, 3);
});
await page.waitForTimeout(700);
const fills = (await page.locator("[data-fills]").first().getAttribute("data-fills")).split(" ").map(Number);
await page.screenshot({ path: `${out}/stage-stacked-${german ? "de" : "en"}-${scheme}.png` });
const stack = await saved("stacked.svg", () =>
  page
    .getByRole("button", { name: say("Picture…", "Bild…") })
    .first()
    .click(),
);
const rows = stack
  .toString()
  .replace(/<[^>]+>/g, "\n")
  .split("\n")
  .map(l => l.trim());
check("both traces are named in the picture", rows.includes("DEPT-135") && rows.includes("¹³C"));
check("the stage leaves room above its lines", fills.length === 2 && fills.every(f => f > 0.3 && f < 1), fills.join());

await page.evaluate(async () => (await import("/src/spectrum/views.ts")).arrange("beside"));
await page.waitForTimeout(400);
// Nothing chosen, nothing written.
wanted = "";
await button("13C").click();
await page.waitForTimeout(400);
check(
  "without a name nothing is said",
  (await page.locator(".notice-line").allInnerTexts()).every(t => !/undefined|null/.test(t)),
);

// Every spectrum stands in the menu of the report.
await page.getByRole("tab", { name: say("Report", "Bericht"), exact: true }).click();
await page.getByRole("button", { name: say("Save…", "Sichern…") }).click();
await page.waitForTimeout(300);
const items = await page.getByRole("menuitem", { name: say(/^Picture of/, /^Bild von/) }).count();
check("all six spectra can be saved from the report", items === 6, items);
await page.screenshot({ path: `${out}/menu-${german ? "de" : "en"}-${scheme}.png` });
const cosy = await saved("cosy.svg", () => page.getByRole("menuitem", { name: /COSY/ }).click());
check("one that is not on the stage is drawn as a whole", said(cosy).length === 2, JSON.stringify(said(cosy)));
await finish(browser);
