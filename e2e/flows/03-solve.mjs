/** The example solved by hand: from the raw data to a recorded conclusion, with nothing but clicks and keys. */
import assert from "node:assert/strict";
import { sleep, until } from "../lib/app.mjs";

export const title = "Solving the example by hand";

/** The constitution published with the data (nmrXiv S3041), as the app writes it. */
const RIGHT = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

export default async function flow({ start, step, shot }) {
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
    for (let i = 0; i < 5 && (await offered(/impurity|Verunreinigung/)) > 0; i++)
      await press(/impurity|Verunreinigung/);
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
    await page.getByRole("button", { name: /one long-range coupling|einer Fernkopplung/ }).click();
    await until("the outcome", async () =>
      /spans? 4 bonds|may span 4|über 4 Bindungen gehen/.test(await page.locator(".doubt-list").innerText()),
    );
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

  await step("closing the window ends everything in order", async () => {
    assert.equal(await app.close(), 0);
    assert.deepEqual(app.problems, []);
  });
}
