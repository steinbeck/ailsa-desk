/** The report as PDF: made from a document that comes with traps, none of which goes off. */
import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, unlinkSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { join } from "node:path";
import { sleep, until } from "../lib/app.mjs";

export const title = "A PDF from a document with a script and a picture from the network";

export default async function flow({ start, step, screen, desk }) {
  const asked = [];
  const trap = createServer((request, answer) => {
    asked.push(request.url);
    answer.end();
  });
  await new Promise(done => trap.listen(0, "127.0.0.1", done));
  const there = `http://127.0.0.1:${trap.address().port}`;
  const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Report</title>
    <link rel="stylesheet" href="${there}/style.css"><style>@page { size: A4; margin: 20mm }</style></head>
    <body><h1>Structure of "<b>evil</b>"</h1><p>One paragraph, 13C, Prüfung.</p><h2>Shifts</h2>
    <img src="${there}/picture.png" alt=""><iframe src="${there}/frame"></iframe><object data="${there}/object"></object>
    <script>new Image().src = "${there}/script"; fetch("${there}/fetch"); document.body.remove();</script></body></html>`;
  const { page, child, close } = await start();
  const documents = join(homedir(), "Documents");
  mkdirSync(documents, { recursive: true });
  const name = `ailsa-e2e-${Date.now()}.pdf`;
  const target = join(documents, name);
  try {
    await step("the dialog of the system asks where to put it", async () => {
      await desk("front", child.pid);
      await page.evaluate(
        ([text, suggested]) => {
          window.printed = window.ailsaDesk.savePdf(text, suggested).then(
            path => ({ path }),
            e => ({ problem: String(e) }),
          );
        },
        [html, name],
      );
      await sleep(2500);
      await screen("dialog");
      await desk("keys", "enter");
      const answer = await page.evaluate(() => window.printed);
      assert.equal(answer.problem, undefined);
      assert.equal(answer.path, target);
    });
    await step("the PDF is whole, tagged and has an outline", async () => {
      await until("the file", () => existsSync(target));
      const pdf = readFileSync(target, "latin1");
      assert.ok(pdf.startsWith("%PDF-") && pdf.trimEnd().endsWith("%%EOF"));
      for (const part of ["/StructTreeRoot", "/Outlines", "/Lang"]) assert.ok(pdf.includes(part), `${part} is missing`);
      // A document emptied by its script would have no headings left for the outline.
      return `${pdf.length} bytes`;
    });
    await step("nothing was loaded and no script ran", async () => {
      await sleep(1000);
      assert.deepEqual(asked, []);
    });
    assert.equal(await close(), 0);
  } finally {
    trap.close();
    if (existsSync(target)) unlinkSync(target);
  }
}
