// Looks at the website as built by site/build.py: every page with axe-core (WCAG 2.2 A and AA), in light and dark; no page wider
// than the screen, down to 320 px; nothing loaded from elsewhere. With a folder it also takes pictures of the main pages.
//   node dev/site.mjs <folder of the site> [folder for pictures]
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { chromium } from "@playwright/test";

const [root, pictures] = process.argv.slice(2);
if (!root) throw new Error("usage: node dev/site.mjs <folder of the site> [folder for pictures]");
const TYPES = {
  ".html": "text/html",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".webp": "image/webp",
  ".otf": "font/otf",
};
const server = createServer((request, response) => {
  const path = normalize(decodeURIComponent(new URL(request.url, "http://x").pathname));
  const file = join(root, path.endsWith("/") ? `${path}index.html` : path);
  try {
    const content = readFileSync(file);
    response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(content);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise(ready => server.listen(0, "127.0.0.1", ready));
const home = `http://127.0.0.1:${server.address().port}/`;
const pages = [
  ...readFileSync(join(root, "sitemap.xml"), "utf8").matchAll(/<loc>[^<]*\/ailsa-desk\/([^<]*)<\/loc>/g),
].map(m => m[1]);

let failed = 0;
const fault = text => {
  failed++;
  console.log(`FAILED ${text}`);
};
const browser = await chromium.launch();
for (const colorScheme of ["light", "dark"]) {
  const context = await browser.newContext({ colorScheme, viewport: { width: 1280, height: 800 }, bypassCSP: true });
  const page = await context.newPage();
  page.on(
    "request",
    r => r.url().startsWith(home) || r.url().startsWith("data:") || fault(`${page.url()} asks for ${r.url()}`),
  );
  page.on("response", r => r.ok() || fault(`${r.url()}: ${r.status()}`));
  page.on("console", m => m.type() === "error" && fault(`${page.url()}: ${m.text()}`));
  for (const address of pages) {
    await page.goto(home + address);
    const { violations } = await new AxeBuilder({ page })
      .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
      .analyze();
    for (const v of violations)
      fault(`/${address} ${colorScheme}: ${v.help} (${v.nodes[0]?.target}, ${v.nodes.length} times)`);
    if (colorScheme === "dark") continue;
    for (const width of [768, 320]) {
      await page.setViewportSize({ width, height: 800 });
      const wide = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      if (wide > 0) fault(`/${address} at ${width} px: ${wide} px too wide`);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
  }
  await context.close();
}
if (pictures) {
  for (const [name, address, options] of [
    ["home-light", "", { colorScheme: "light", viewport: { width: 1360, height: 900 } }],
    ["home-dark", "", { colorScheme: "dark", viewport: { width: 1360, height: 900 } }],
    ["home-phone", "", { colorScheme: "light", viewport: { width: 390, height: 800 } }],
    ["install", "install/", { colorScheme: "light", viewport: { width: 1360, height: 900 } }],
    ["commands-dark", "develop/commands/", { colorScheme: "dark", viewport: { width: 1360, height: 900 } }],
    ["help-de", "help/de/", { colorScheme: "light", viewport: { width: 1000, height: 800 } }],
  ]) {
    const page = await browser.newPage(options);
    await page.goto(home + address);
    await page.evaluate(() => {
      for (const image of document.images) image.loading = "eager";
    });
    await page.waitForLoadState("networkidle");
    await page.screenshot({ path: join(pictures, `${name}.png`), fullPage: name.startsWith("home") });
    await page.close();
  }
}
await browser.close();
server.close();
console.log(failed ? `${failed} faults` : `${pages.length} pages, light and dark, 320 to 1280 px: all fine`);
process.exit(failed ? 1 : 0);
