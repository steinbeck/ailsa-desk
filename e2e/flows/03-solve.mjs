/** The example solved by hand: from the raw data to a recorded conclusion and its PDF, with nothing but clicks and keys. */
import assert from "node:assert/strict";
import { copyFileSync, existsSync, readdirSync, readFileSync, unlinkSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { sleep, until } from "../lib/app.mjs";

export const title = "Solving the example by hand";

/** The constitution published with the data (nmrXiv S3041), as the app writes it. */
const RIGHT = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

export default async function flow({ start, step, shot, screen, desk, folder }) {
  const app = await start();
  const { page } = app;
  const guide = page.locator(".guide");
  /** Does what the line at the top offers. */
  const press = async name => {
    await guide.getByRole("button", { name }).click();
    await sleep(500);
  };
  const offered = name => guide.getByRole("button", { name }).count();
  const left = async () => (await page.locator(".remains-number").textContent())?.trim() ?? "";
  const settled = () =>
    until("the search that follows every change", async () =>
      /^[\d\s.,]+\s?(structures?|Struktur(en)?)$/.test(await left()),
    );

  await step("the example opens", async () => {
    await page.getByRole("button", { name: /Try the example|Beispiel ausprobieren/ }).click();
    await page.locator(".chip").first().waitFor({ timeout: 60_000 });
    // While the tour leads, the line at the top is silent.
    await page.getByRole("button", { name: /Leave the tour|Tour verlassen/ }).click();
  });

  await step("the formula is entered", async () => {
    await page.locator(".formula").click();
    await page.locator(".formula").fill("C14H18O2");
    await page.keyboard.press("Enter");
    await until("the question about the lines", async () => (await offered(/8 × (noise|Rauschen)/)) === 1);
  });

  await step("signals, impurity, atoms", async () => {
    await press(/8 × (noise|Rauschen)/);
    // Fewer than five lines do not belong to the substance; each is asked about.
    // On a slow computer the next question takes a moment, so wait for it before deciding which one it is.
    for (let i = 0; i < 6; i++) {
      await until(
        "the next question",
        async () => (await offered(/impurity|Verunreinigung|Propose atoms|Atome vorschlagen/)) > 0,
      );
      if ((await offered(/impurity|Verunreinigung/)) === 0) break;
      await press(/impurity|Verunreinigung/);
    }
    await press(/Propose atoms|Atome vorschlagen/);
    await until("sixteen atoms", async () => (await page.locator(".atom-row").count()) === 16);
    await shot(page, "atoms");
    return `${await page.locator(".atom-row").count()} atoms`;
  });

  await step("neighbours and correlations", async () => {
    await press(/COSY/);
    await press(/HMBC/);
    await settled();
    await until("the chemistry runtime", async () => (await page.locator(".candidate").count()) > 0, 120_000);
    if ((await offered(/Yes, bond it|Ja, mit/)) > 0) {
      await press(/Yes, bond it|Ja, mit/);
      await settled();
    }
    await shot(page, "candidates");
    return left();
  });

  await step("the published structure is on rank 1", async () => {
    // The order comes a moment after the number.
    await until("the order of the candidates", async () =>
      /ppm/.test(await page.locator(".candidate").first().innerText()),
    );
    const first = (await page.locator(".candidate svg").first().getAttribute("aria-label")) ?? "";
    assert.ok(first.includes(RIGHT), `first is ${first}`);
    const mean = Number.parseFloat((await page.locator(".candidate strong").first().innerText()).replace(",", "."));
    assert.ok(mean > 0 && mean < 3, `mean deviation ${mean}`);
    return `${await left()}, ${mean} ppm`;
  });

  await step("the result is doubted once: a coupling over four bonds", async () => {
    await page.getByRole("tab", { name: /Doubts|Zweifel/ }).click();
    await page
      .getByRole("button", { name: /long-range couplings|Fernkopplungen/ })
      .first()
      .click();
    // With one and with two couplings over four bonds allowed: does the first candidate stay first?
    await until("the outcome", async () => {
      const rows = page.locator(".stability tbody tr");
      return (await rows.count()) === 3 && (await rows.locator("strong").count()) === 2;
    });
    await shot(page, "doubts");
  });

  await step("the conclusion is recorded with what speaks against it", async () => {
    await page.getByRole("button", { name: /Conclude…|Schluss ziehen…/ }).click();
    await until("the strongest rival", async () => /rival|Rivale/.test(await page.locator(".conclude").innerText()));
    await shot(page, "conclude");
    await page.getByRole("button", { name: /Record conclusion|Schluss festhalten/ }).click();
    await page.locator(".conclusion").waitFor({ timeout: 60_000 });
    await shot(page, "concluded");
    const last = await page.locator(".record .step").last().innerText();
    assert.match(last, /candidate 1 of \d+ \(\d\.\d ppm\)|Kandidat 1 von \d+ \(\d\.\d ppm\)/);
    const named = page.locator(".candidate", { has: page.locator(".candidate-concluded") });
    const drawing = (await named.locator("svg").first().getAttribute("aria-label")) ?? "";
    assert.ok(drawing.includes(RIGHT), `the conclusion names ${drawing}`);
    // Whether even the best one is good enough must be readable without scrolling.
    const figures = await named.locator(".candidate-text p", { hasText: /largest|größte/ }).boundingBox();
    const list = await page.locator(".candidates").boundingBox();
    assert.ok(figures && list && figures.y + figures.height <= list.y + list.height, "the deviation is cut off");
  });

  await step("the report leads from a statement to the measured peak", async () => {
    await page.getByRole("tab", { name: /^(Report|Bericht)$/ }).click();
    await page.locator(".report .structure").first().waitFor({ timeout: 60_000 });
    const head = await page.locator(".report h1").innerText();
    assert.match(head, /Proposed structure|Vorgeschlagene Struktur/);
    await shot(page, "report");
    await page.locator(".report .claim", { hasText: "0.93 / 163.11" }).first().click();
    await page.locator(".evidence img").first().waitFor({ timeout: 20_000 });
    await shot(page, "evidence");
    return head;
  });

  await step("the way there can be looked at again, and nothing changes", async () => {
    await page.getByRole("tab", { name: /Correlations|Korrelationen/ }).click();
    const marks = () =>
      page
        .locator(".view table [data-status]")
        .evaluateAll(all => all.map(m => m.getAttribute("data-status")).join(" "));
    const seen = async () => `${await page.locator(".atoms").innerText()} ${await marks()}`;
    const [case_, record, number] = [await seen(), await page.locator(".record").innerText(), await left()];
    const past = page.locator(".past");
    const button = name => past.getByRole("button", { name });
    await page.getByRole("button", { name: /^(Look back|Zurückschauen)$/ }).click();
    await past.waitFor();
    assert.equal(await seen(), case_, "the last step differs from the project");
    await button(/^(To the beginning|Zum Anfang)$/).click();
    await until("the empty project", async () => (await page.locator(".atom-row").count()) === 0);
    await past.locator(".choose-button").click();
    await page.getByRole("option", { name: /Fast|Schnell/ }).click();
    await button(/^(Play|Abspielen)$/).click();
    await until("the atoms", async () => (await page.locator(".atom-row").count()) === 16, 60_000);
    await shot(page, "looking-back");
    const steps = await page.locator(".record .step").count();
    await until(
      "the last step",
      async () =>
        (await page
          .locator(".record .step")
          .nth(steps - 1)
          .getAttribute("aria-current")) === "step",
      60_000,
    );
    assert.equal(await seen(), case_, "playing ends elsewhere than the project");
    await button(/^(Back to the present|Zurück zur Gegenwart)$/).click();
    await settled();
    assert.equal(await left(), number);
    assert.equal(await page.locator(".record").innerText(), record, "looking back left something in the record");
    // Playing went to where each step happened; the next one is about the report.
    await page.getByRole("tab", { name: /^(Report|Bericht)$/ }).click();
    await page.locator(".report h1").waitFor();
    return `${steps} steps`;
  });

  // During development the same flow runs in a browser, where there is no dialog of the system.
  if (!app.child) return;

  // In a container GTK cannot draw a dialog: it loads its icons in a sandbox of its own, which is forbidden there.
  if (!process.env.NO_DIALOGS)
    await step("the report becomes a PDF where the dialog of the system says", async () => {
      // The system says where documents go. A Linux without such a folder proposes the home folder.
      const places = [join(homedir(), "Documents"), homedir()].filter(existsSync);
      const before = new Set(places.flatMap(place => readdirSync(place).map(name => join(place, name))));
      let target = null;
      try {
        await page.getByRole("tab", { name: /^(Report|Bericht)$/ }).click();
        await desk("front", app.child.pid);
        await page.getByRole("button", { name: /Report as PDF…|Bericht als PDF…/ }).click();
        await sleep(3500);
        await screen("pdf-dialog");
        // The suggested name is taken as it is.
        await desk("keys", "enter");
        const name = await until(
          "the news of the PDF",
          async () => /: (.+\.pdf)$/.exec((await page.locator(".notice-line").innerText()).split("\n")[0])?.[1],
          60_000,
        );
        target = places.map(place => join(place, name)).find(file => existsSync(file) && !before.has(file)) ?? null;
        assert.ok(target, `no new ${name} in ${places.join(" or ")}`);
        const pdf = readFileSync(target, "latin1");
        assert.ok(pdf.startsWith("%PDF-") && pdf.trimEnd().endsWith("%%EOF"));
        for (const part of ["/StructTreeRoot", "/Outlines"]) assert.ok(pdf.includes(part), `${part} is missing`);
        // Kept with the pictures, to be read page by page.
        copyFileSync(target, join(folder, "report.pdf"));
        return `${name}, ${Math.round(pdf.length / 1000)} kB`;
      } finally {
        if (target && existsSync(target)) unlinkSync(target);
      }
    });

  await step("closing the window ends everything in order", async () => {
    assert.equal(await app.close(), 0);
    assert.deepEqual(app.problems, []);
  });
}
