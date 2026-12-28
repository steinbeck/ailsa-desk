// Development only: goes through the settings page for AI services and takes pictures. No service outside is contacted, and
// the key typed is not one.
//   node dev/access.mjs <folder for pictures> <address>
import { chromium } from "@playwright/test";

const [out = ".", address = "http://127.0.0.1:5199/"] = process.argv.slice(2);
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
  const shot = part => page.screenshot({ path: `${out}/${name}-${part}.png` });
  const row = title => page.locator(".access-row", { hasText: title });
  await page.goto(address);
  await page.waitForSelector(".start");
  await page.keyboard.press("ControlOrMeta+,");
  await page.getByRole("tab", { name: /AI access|KI-Zugänge/ }).click();
  await page.waitForTimeout(300);
  await shot("1-list");
  await row("Claude Code")
    .getByRole("button", { name: /Set up|Einrichten/ })
    .click();
  await page.waitForTimeout(4000);
  await shot("2-claude-code");
  await row("Claude API")
    .getByRole("button", { name: /Set up|Einrichten/ })
    .click();
  await page.waitForTimeout(400);
  await shot("3-claude-api");
  await page.getByLabel(/^(Key|Schlüssel)$/).fill("two words");
  await page.getByRole("button", { name: /Save key|Schlüssel sichern/ }).click();
  await page.getByRole("alert").waitFor();
  await shot("4-no-key");
  await page.getByRole("button", { name: /^(Add|Hinzufügen)/ }).click();
  await page.waitForTimeout(150);
  await shot("5-add");
  await page.getByRole("menuitem", { name: "Ollama" }).click();
  await page.waitForTimeout(1500);
  await page.locator(".access-details").scrollIntoViewIfNeeded();
  await shot("6-ollama");
  await page.getByRole("button", { name: /Remove connection|Verbindung entfernen/ }).click();
  await shot("7-sure");
  await page.getByRole("button", { name: /^(Remove|Entfernen)$/ }).click();
  await page.waitForTimeout(400);
  await page.locator(".access-list ~ h3").scrollIntoViewIfNeeded();
  await page.locator(".settings-page").evaluate(e => e.scrollTo(0, e.scrollHeight));
  await page.waitForTimeout(150);
  await shot("8-limits");
  await page.close();
}
await browser.close();
