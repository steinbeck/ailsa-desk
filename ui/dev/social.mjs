// Draws the preview picture of the repository and the website (docs/images/social.png) from the built website.
//   node dev/social.mjs <folder of the site> <picture.png>
import { readFileSync } from "node:fs";
import { chromium } from "@playwright/test";

const [root, target] = process.argv.slice(2);
if (!root || !target) throw new Error("usage: node dev/social.mjs <folder of the site> <picture.png>");
const read = name => readFileSync(`${root}/${name}`);
const [drawing] = read("index.html")
  .toString()
  .match(/<svg viewBox="12 32[\s\S]*?<\/svg>/);
const chart = drawing.replace(/viewBox="[^"]*"/, 'viewBox="740 97 302 280" preserveAspectRatio="xMidYMid slice"');
const font = `data:font/otf;base64,${read("files/SourceSerif4-Semibold.otf").toString("base64")}`;
const css = read("files/style.css").toString().replace("SourceSerif4-Semibold.otf", font);
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 640 }, colorScheme: "light" });
await page.setContent(`<style>${css}
  body { position: relative; width: 1280px; height: 640px; overflow: hidden; }
  .drawing { position: absolute; inset: 0 0 0 590px; }
  .drawing svg { width: 100%; height: 100%; }
  .words { position: absolute; inset: 0 auto 0 0; padding: 64px 0 0 72px; }
  .words svg { display: block; width: 104px; height: 104px; margin-bottom: 34px; }
  h1 { margin-bottom: 22px; font-size: 76px; }
  p { max-width: 14em; margin: 0; font-size: 32px; line-height: 1.35; text-wrap: balance; }
  .terms { position: absolute; left: 72px; bottom: 52px; color: var(--ink-soft); font-size: 23px; }
</style>
<div class="drawing">${chart}</div>
<div class="words">${read("files/icon.svg")}<h1>Ailsa-Desk</h1>
<p>Structure elucidation from NMR data, for macOS, Windows and Linux</p></div>
<p class="terms">Open source, MIT licence</p>`);
await page.evaluate(() => document.fonts.ready);
await page.screenshot({ path: target });
await browser.close();
