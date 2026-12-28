// Development only: goes through the window for known compounds and takes pictures.
//   node dev/lookup.mjs <folder for pictures> <address> [path of a reference database]
import { chromium } from "@playwright/test";

const [out = ".", address = "http://127.0.0.1:5199/", database] = process.argv.slice(2);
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
  page.on("dialog", d => d.accept(database));
  const shot = part => page.screenshot({ path: `${out}/${name}-${part}.png` });
  await page.goto(address);
  await page.waitForSelector(".start");
  await page.getByRole("button", { name: /Search known|Bekannte Verb/ }).click();
  await page.getByRole("heading", { name: /not on this computer|noch nicht auf/ }).waitFor();
  await page.waitForTimeout(300);
  await shot("1-absent");
  await page.getByRole("button", { name: /^Download|herunterladen/ }).click();
  await page.getByRole("progressbar").waitFor();
  await page.waitForTimeout(3500);
  await shot("2-downloading");
  await page.getByRole("button", { name: /Pause|Anhalten/ }).click();
  await page.getByRole("button", { name: /Continue|Weitermachen/ }).waitFor();
  await shot("3-paused");
  if (database) {
    await page.getByRole("button", { name: /Delete what|Angekommenes/ }).click();
    await page.getByRole("button", { name: /Use a file|Vorhandene/ }).click();
  } else {
    await page.getByRole("button", { name: /Continue|Weitermachen/ }).click();
  }
  const signals = page.getByRole("textbox", { name: /signals|Signale/ });
  await signals.waitFor({ timeout: 90000 });
  // Camphor as in textbooks; one line too many and one missing.
  await signals.fill(
    "219.7 (C), 57.8 (C), 46.8 (C), 43.3 (CH2), 43.1 (CH), 29.9 (CH2), 27.1 (CH2), 19.8, 19.2, 77.2 xyz",
  );
  await page.getByRole("textbox", { name: /formula|formel/ }).fill("C10H16O");
  await shot("4-asked");
  await page.getByRole("button", { name: /^(Search|Suchen)$/ }).click();
  await page.locator(".lookup-compound").first().waitFor();
  await page.waitForTimeout(1500);
  await shot("5-found");
  await page.locator(".lookup-lines tbody tr").nth(2).hover();
  await page.waitForTimeout(200);
  await shot("6-line");
  const measured = page.locator(".lookup-compound", { hasText: /measured|gemessen/ }).first();
  if (await measured.isVisible()) {
    await measured.click();
    await shot("7-measured");
  }
  await page.getByRole("button", { name: /About the data|Über die Daten/ }).click();
  await shot("8-about");
  await page.getByRole("button", { name: /Delete the database|Datenbank löschen|Stop using|nicht mehr/ }).click();
  const sure = page.getByRole("button", { name: /Delete it now|Jetzt löschen/ });
  if (await sure.isVisible()) await sure.click();
  await page.getByRole("heading", { name: /not on this computer|noch nicht auf/ }).waitFor();
  await page.close();
}
await browser.close();
