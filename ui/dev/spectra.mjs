// Development only: imports a folder and takes a picture of every spectrum.  node dev/spectra.mjs <data folder> <out folder>
import { chromium } from "@playwright/test";

const [folder, out] = process.argv.slice(2);
const browser = await chromium.launch({ args: ["--enable-gpu", "--use-angle=metal", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({
  viewport: { width: 1280, height: 800 },
  colorScheme: "light",
  locale: "en-GB",
  deviceScaleFactor: 2,
});
page.on("console", m => m.type() === "error" && console.log(m.text()));
page.on("pageerror", e => console.log(String(e)));
await page.goto(process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/");
await page.getByRole("button", { name: /Start without/ }).click();
await page.waitForSelector(".frame .views");
const t0 = Date.now();
const said = await page.evaluate(async path => {
  const { run } = await import("/src/core/client.ts");
  try {
    return (await run("data.import", { paths: [path] })).text.en;
  } catch (e) {
    return String(e);
  }
}, folder);
console.log(said, Date.now() - t0, "ms");
await page.getByRole("tab", { name: "Spectra" }).click();
await page.waitForSelector(".chip");
for (const chip of await page.locator(".chip").all()) {
  const name = (await chip.textContent()).replace(/\W+/g, "_");
  await chip.click();
  await page.waitForTimeout(900);
  await page.screenshot({ path: `${out}/spectrum-${name}.png` });
  console.log(name);
}
await browser.close();
