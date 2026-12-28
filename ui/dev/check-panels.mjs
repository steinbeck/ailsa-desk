// Development only: axe-core (WCAG 2.2 A and AA) on everything beside the spectra, in light and dark. The views and windows of
// the rest of the app are looked at by accessible.mjs.   AILSA_DESK_PAGE=… node dev/check-panels.mjs
import AxeBuilder from "@axe-core/playwright";
import { chromium } from "@playwright/test";
import { ADDRESS, check, choose, finish, openExample } from "./operate.mjs";

const RULES = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
let browser;
for (const colorScheme of ["light", "dark"]) {
  await browser?.close();
  browser = await chromium.launch({ args: ["--enable-gpu", "--use-angle=metal", "--ignore-gpu-blocklist"] });
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: "en-GB", colorScheme });
  const page = await context.newPage();
  await page.goto(ADDRESS);
  await openExample(page);
  await page.waitForSelector(".chip");
  await page.evaluate(async () => {
    const { run } = await import("/src/core/client.ts");
    const { useProject, allOf } = await import("/src/core/project.ts");
    const all = kind => allOf(useProject.getState().entities, kind);
    const of = label => all("spectrum").find(s => s.label === label).id;
    await run("sample.set", { formula: "C14H18O2" });
    await run("peaks.pick", { spectrum: of("13C"), min_snr: 8 });
    const foreign = all("peak").filter(p => Math.abs(p.at[0] - 29.71) < 0.05);
    await run("peaks.set_role", { peaks: foreign.map(p => p.id), role: "impurity" });
    await run("atoms.propose", {});
    await run("ranges.detect", { spectrum: of("1H"), min_snr: 20 });
  });
  const look = async what => {
    await page.waitForTimeout(400);
    const { violations } = await new AxeBuilder({ page }).withTags(RULES).analyze();
    const said = violations.flatMap(v => v.nodes.map(n => `${v.id} ${n.target.join(" ")}`));
    check(`${colorScheme}: ${what}`, said.length === 0, said.join("; "));
  };
  const tab = name => page.getByRole("tab", { name, exact: true }).click();
  await choose(page, "13C");
  await page.getByRole("button", { name: "Details" }).click();
  await look("signals");
  await page.locator(".signal-row").nth(3).click({ button: "right" });
  await look("menu of a signal");
  await page.keyboard.press("Escape");
  await choose(page, "1H");
  await tab("Integrals");
  await page.locator(".integral-row").first().click();
  await look("integrals");
  await tab("Processing");
  await look("processing, 1D");
  await choose(page, "HSQC");
  await look("processing, 2D");
  await tab("About");
  await look("about");
  await page.evaluate(async () => (await import("/src/workbench/FormulaDialog.tsx")).askFormula(219.138));
  await page.waitForTimeout(500);
  await look("formula from a mass");
}
await finish(browser);
