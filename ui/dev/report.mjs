// Development only: solves the example and takes pictures of the report and what belongs to it.
//   node dev/report.mjs <folder> [en-GB|de-DE] [light|dark] [address]
import { chromium } from "@playwright/test";

const [out, locale = "en-GB", colorScheme = "light", address = "http://127.0.0.1:5199/"] = process.argv.slice(2);
const german = locale.startsWith("de");
const say = (en, de) => (german ? de : en);
const browser = await chromium.launch({ args: ["--enable-gpu", "--use-angle=metal", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({
  viewport: { width: 1280, height: 800 },
  colorScheme,
  locale,
  deviceScaleFactor: 2,
});
page.on("console", m => m.type() === "error" && console.log(m.text()));
page.on("pageerror", e => console.log(String(e)));
const shot = name => page.screenshot({ path: `${out}/${name}-${german ? "de" : "en"}-${colorScheme}.png` });
const press = async name => {
  await page.locator(".guide").getByRole("button", { name }).click();
  await page.waitForTimeout(700);
};
await page.goto(address);
await page.getByRole("button", { name: say("Try the example", "Beispiel ausprobieren") }).click();
await page.waitForSelector(".chip");
await page.locator(".formula").click();
await page.locator(".formula").fill("C14H18O2");
await page.keyboard.press("Enter");
await page.waitForTimeout(300);
await press(say(/Pick above/, /auswählen/));
for (let i = 0; i < 4; i++) {
  const impurity = page.locator(".guide").getByRole("button", { name: say(/is impurity/, /ist Verunreinigung/) });
  if (!(await impurity.count())) break;
  await impurity.click();
  await page.waitForTimeout(500);
}
await press(say("Propose atoms", "Atome vorschlagen"));
await press(say(/correlations from COSY/, /Korrelationen aus COSY/));
await press(say(/correlations from HMBC/, /Korrelationen aus HMBC/));
await page.waitForTimeout(2500);
const bond = page.locator(".guide").getByRole("button", { name: say(/Yes, bond it/, /Ja, mit/) });
if (await bond.count()) await bond.click();
await page.waitForTimeout(3000);
await page.getByRole("tab", { name: say("Report", "Bericht") }).click();
await page.waitForSelector(".report .structure").catch(() => shot("report-failed"));
await page.waitForTimeout(500);
await shot("report-1");
await page
  .locator(".report .claim")
  .filter({ hasText: /0\.93 \/ 163\.11/ })
  .first()
  .click();
await page.waitForSelector(".evidence img");
await page.waitForTimeout(300);
await shot("report-2-evidence");
await page.locator(".report").getByRole("rowheader", { name: "HMBC" }).first().scrollIntoViewIfNeeded();
await shot("report-3-tables");
await page.getByRole("button", { name: say("Text for a journal…", "Text für eine Zeitschrift…") }).click();
await page.waitForTimeout(500);
await shot("report-4-journal");
await page.getByRole("tab", { name: "J. Nat. Prod." }).click();
await page.waitForTimeout(500);
await shot("report-5-table");
await browser.close();
