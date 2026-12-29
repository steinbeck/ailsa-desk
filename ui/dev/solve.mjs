// Development only: solves the example with nothing but clicks and keys, one picture per step.  node dev/solve.mjs <folder>
import { chromium } from "@playwright/test";
import { DRAWING } from "./operate.mjs";

const out = process.argv[2];
const browser = await chromium.launch({ args: DRAWING });
const page = await browser.newPage({
  viewport: { width: 1280, height: 800 },
  colorScheme: "light",
  locale: "en-GB",
  deviceScaleFactor: 2,
});
page.on("console", m => m.type() === "error" && console.log(m.text()));
page.on("pageerror", e => console.log(String(e)));
let n = 0;
const shot = async name => page.screenshot({ path: `${out}/solve-${String(++n).padStart(2, "0")}-${name}.png` });
const say = async () =>
  console.log(
    `  ${(await page.locator(".guide p").allTextContents()).join()} | ${await page.locator(".remains-number").textContent()}`,
  );
const press = async name => {
  await page.locator(".guide").getByRole("button", { name }).click();
  await page.waitForTimeout(700);
  await say();
};
const t0 = Date.now();
await page.goto(process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/");
// The second name is that of a data folder in which the tour has been begun before.
await page.getByRole("button", { name: /^(Try the example|From the beginning)$/ }).click();
await page.waitForSelector(".chip");
// While the tour leads, the line at the top is silent.
await page.getByRole("button", { name: "Leave the tour" }).click();
await say();
await page.locator(".formula").click();
await page.locator(".formula").fill("C14H18O2");
await page.keyboard.press("Enter");
await page.waitForTimeout(300);
await say();
await press("Pick above 8 × noise");
await shot("picked");
for (
  let i = 0;
  i < 4 &&
  (await page
    .locator(".guide")
    .getByRole("button", { name: /is impurity/ })
    .count());
  i++
)
  await press(/is impurity/);
await press("Propose atoms");
await shot("atoms");
await press(/Propose correlations from COSY/);
await press(/Propose correlations from HMBC/);
await page.waitForTimeout(2500);
await say();
await shot("hmbc");
if (
  await page
    .locator(".guide")
    .getByRole("button", { name: /Yes, bond it/ })
    .count()
)
  await press(/Yes, bond it/);
await page.waitForTimeout(2500);
await page.getByRole("tab", { name: "Correlations" }).click();
await say();
await shot("links");
await page.getByRole("tab", { name: "Doubts" }).click();
await page.locator(".whatif:not(.stability) tbody .button").first().waitFor();
await shot("doubts");
await page.getByRole("button", { name: "Search with long-range couplings" }).click();
await page.waitForTimeout(2500);
await shot("long-range");
await page.getByRole("tab", { name: "Compare" }).click();
await page.waitForTimeout(400);
await shot("compare");
console.log(await page.locator(".candidate-text").first().textContent(), `${Date.now() - t0} ms`);
await page.getByRole("button", { name: "Conclude…" }).click();
await page.waitForTimeout(1500);
await shot("conclude");
await page.getByRole("button", { name: "Record conclusion" }).click();
await page.locator(".conclusion").waitFor();
await shot("concluded");
await page.emulateMedia({ colorScheme: "dark" });
await page.getByRole("tab", { name: "Doubts" }).click();
await page.locator(".whatif:not(.stability)").scrollIntoViewIfNeeded();
await page.waitForTimeout(500);
await shot("dark-doubts");
await page.getByRole("tab", { name: "Spectra" }).click();
await page.locator(".chip", { hasText: "HMBC" }).click();
await page.waitForTimeout(1500);
await shot("dark-hmbc");
// Where it has to end: the structure of the example first, with its usual deviation.
const first = page.locator(".candidate").first();
const drawn = await first
  .locator("[aria-label]")
  .evaluateAll(all => all.map(e => e.getAttribute("aria-label")).join(" "));
const fine = drawn.includes("CC1CCC2(C)C(=O)c3ccoc3CC12C") && (await first.textContent()).includes("1.9 ppm");
console.log(fine ? "solved: the right structure is first" : `NOT solved: ${drawn}`);
await browser.close();
process.exit(fine ? 0 : 1);
