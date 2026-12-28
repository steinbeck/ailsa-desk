// Takes the pictures of README and website: solves the example with clicks and shows four views, light and dark.
//   node dev/pictures.mjs <folder>        (AILSA_DESK_PAGE as for the other scripts)
import { check, finish, openExample, start } from "./operate.mjs";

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

await openExample(page);
await page.locator(".formula").fill("C14H18O2");
await page.keyboard.press("Enter");
await step(/Pick above/);
for (let i = 0; i < 4 && (await offered(/is impurity/)); i++) await step(/is impurity/);
await step("Propose atoms");
await step(/Propose correlations from COSY/);
await step(/Propose correlations from HMBC/);
await settled();
await page.waitForSelector(".candidate");
await take("spectra");
await step(/Yes, bond it/);
await settled();
await view("Correlations");
await take("correlations");
await view("Doubts");
await page.locator(".whatif tbody .button").first().waitFor({ timeout: 60000 });
await page.locator(".whatif").scrollIntoViewIfNeeded();
await take("doubts");
await view("Compare");
await page.waitForTimeout(500);
await take("compare");
check(
  "the right structure comes first",
  /1\.9 ppm/.test((await page.locator(".candidate-text").first().textContent()) ?? ""),
);
await finish(browser);
