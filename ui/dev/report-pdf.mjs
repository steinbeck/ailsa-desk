// Development only: prints documents of the report as the window does, without script and without network.
//   node dev/report-pdf.mjs <report.html> <report.pdf> [<report.html> <report.pdf> …]
import { readFileSync } from "node:fs";
import { chromium } from "@playwright/test";

const files = process.argv.slice(2);
const browser = await chromium.launch();
const context = await browser.newContext({ javaScriptEnabled: false, offline: true });
for (let i = 0; i + 1 < files.length; i += 2) {
  const page = await context.newPage();
  page.on("console", m => console.log(`${files[i]}: ${m.text()}`));
  page.on("request", r => /^(data|about):/.test(r.url()) || console.log(`${files[i]} asks for ${r.url()}`));
  await page.setContent(readFileSync(files[i], "utf8"));
  await page.pdf({ path: files[i + 1], preferCSSPageSize: true, printBackground: true, tagged: true, outline: true });
  await page.close();
}
await browser.close();
