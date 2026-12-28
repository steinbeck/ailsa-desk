// Development only: opens the interface in a browser, fills it and takes pictures.  node dev/shots.mjs <folder>
import { chromium } from "@playwright/test";
import { fillExample } from "./example.mjs";

const out = process.argv[2] ?? ".";
const browser = await chromium.launch();
for (const [name, colorScheme, locale] of [
  ["light", "light", "en-GB"],
  ["dark", "dark", "de-DE"],
]) {
  const page = await browser.newPage({
    viewport: { width: 1280, height: 800 },
    colorScheme,
    locale,
    deviceScaleFactor: 2,
  });
  page.on("console", m => m.type() === "error" && console.log(name, m.text()));
  page.on("pageerror", e => console.log(name, String(e)));
  await page.goto(process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/");
  await page.waitForSelector(".start");
  await page.screenshot({ path: `${out}/${name}-start.png` });
  await page.getByRole("button", { name: /Start without|Ohne Spektren/ }).click();
  await page.waitForSelector(".frame .views");
  await fillExample(page);
  await page.waitForFunction(() => /\d/.test(document.querySelector(".remains-number")?.textContent ?? ""), null, {
    timeout: 15000,
  });
  await page.getByRole("gridcell", { name: /163\.11 \/ 0\.93/ }).click();
  await page.screenshot({ path: `${out}/${name}-links.png` });
  await page.waitForSelector(".candidate", { timeout: 30000 }).catch(() => console.log(name, "no candidates"));
  await page.screenshot({ path: `${out}/${name}-links.png` });
  await page.getByRole("tab", { name: /Compare|Vergleich/ }).click();
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${out}/${name}-compare.png` });
  await page.close();
}
await browser.close();
