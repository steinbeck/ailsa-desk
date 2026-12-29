// Takes the pictures of README and website: solves the example with clicks and shows eight views, light and dark. The section
// of the HMBC for the head of the website comes from the core as SVG (chart.svg).
//   node dev/pictures.mjs <folder>        (AILSA_DESK_PAGE as for the other scripts)
import { writeFileSync } from "node:fs";
import { check, finish, start } from "./operate.mjs";

const out = process.argv[2];
if (!out) throw new Error("usage: node dev/pictures.mjs <folder>");
const { browser, page } = await start({ ratio: 2 });

async function take(name) {
  await page.mouse.move(640, 60);
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.waitForTimeout(900);
    await page.screenshot({ path: `${out}/${name}-${colorScheme}.png` });
  }
  await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
}
const step = async name => {
  await page.locator(".guide").getByRole("button", { name }).first().click();
  await page.waitForTimeout(700);
};
const offered = name => page.locator(".guide").getByRole("button", { name }).count();
const view = name => page.getByRole("tab", { name }).click();
/** The search that follows every change has ended. */
const settled = () =>
  page.waitForFunction(() => /^\d/.test(document.querySelector(".remains-number")?.textContent ?? ""), null, {
    timeout: 30000,
  });

// Not by the button on the start screen, which begins the tour as well.
await page.evaluate(async () => (await import("/src/core/actions.ts")).openExample());
await page.waitForSelector(".chip");
await page.locator(".formula").fill("C14H18O2");
await page.keyboard.press("Enter");
await step(/Pick above/);
// For the page about the first structure, as the three at the end.
await step("Look at them");
await take("first-signals");
for (let i = 0; i < 4 && (await offered(/is impurity/)); i++) await step(/is impurity/);
await step("Propose atoms");
await step(/Propose correlations from COSY/);
await step(/Propose correlations from HMBC/);
await settled();
await page.waitForSelector(".candidate");
await take("spectra");
const chart = await page.evaluate(async () => {
  const { request } = await import("/src/core/client.ts");
  const { useProject, allOf } = await import("/src/core/project.ts");
  const hmbc = allOf(useProject.getState().entities, "spectrum").find(s => s.label === "HMBC");
  const section = {
    region: [
      [63, 11],
      [1.56, 0.66],
    ],
    level: 18,
    gain: null,
    below: [],
    width: 1240,
    height: 440,
  };
  const drawn = { marks: true, names: "none", atoms: "none", chosen: [], pixels: 2000, black: false, language: "en" };
  const { bytes } = await request("picture", { format: "svg", wish: { spectrum: hmbc.id, ...section, ...drawn } });
  return new TextDecoder().decode(bytes);
});
writeFileSync(`${out}/chart.svg`, chart);
await step(/Yes, bond it/);
await settled();
await view("Correlations");
await take("correlations");
await view("Doubts");
await page.locator(".whatif:not(.stability) tbody .button").first().waitFor({ timeout: 60000 });
await page.locator(".whatif:not(.stability)").scrollIntoViewIfNeeded();
await take("doubts");
await view("Compare");
await page.waitForTimeout(500);
await take("compare");
await page.getByRole("button", { name: "AI…" }).click();
await page.getByRole("dialog").getByRole("list").first().waitFor();
await page.waitForTimeout(500);
await take("ai");
await page.keyboard.press("Escape");
await page.locator("#side-right").getByRole("button", { name: "Conclude…" }).click();
await page.getByRole("dialog").getByText("Still open").waitFor();
await take("first-conclusion");
await page.getByRole("button", { name: "Record conclusion" }).click();
await page.locator(".conclusion").waitFor();
await view("Report");
await page.getByRole("heading", { name: "Proposed structure" }).waitFor();
await take("first-report");
check(
  "the right structure comes first",
  /1\.9 ppm/.test((await page.locator(".candidate").first().textContent()) ?? ""),
);
await finish(browser);
