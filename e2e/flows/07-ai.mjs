/**
 * The example solved by an AI while a person watches: paused once, a correlation changed by hand, continued.
 *
 * With `AILSA_DESK_REAL_AI=1` the Claude Code of this computer does it; that uses the quota of whoever is signed in there. Otherwise
 * the stand-in of `crates/desk-ai-check` plays it (`--stand-ins`).
 */
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { sleep, until } from "../lib/app.mjs";

export const title = "An AI solves the example, a person corrects it";

const REAL = process.env.AILSA_DESK_REAL_AI === "1";
const RIGHT = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

export const skip = ({ standIn }) =>
  REAL || standIn ? null : "neither the real Claude Code nor the stand-in was asked for";

export default async function flow({ start, step, shot, folder, standIn }) {
  if (!REAL) standIn.play(JSON.parse(readFileSync(join(import.meta.dirname, "..", "lib", "ai-script.json"), "utf8")));
  const app = await start();
  const { page } = app;
  const bar = page.locator(".ai-bar");
  const state = () => bar.getAttribute("data-state");
  const button = name => bar.getByRole("button", { name });
  const record = () => page.locator(".record > li").allInnerTexts();
  const over = async () =>
    (await bar.count()) ? !["running", "paused", "asking", "taken_over"].includes(await state()) : true;

  /** What a person would say who wants the AI to work it out, and their own correlation left alone. */
  const answer = async () => {
    await shot(page, "asked");
    const field = page.locator(".ai-answer");
    if (await button(/^(Yes, change it|Ja, ändern)$/).count()) {
      await field.fill("I want this to stay as I set it.");
      await button(/^(No, leave it|Nein, so lassen)$/).click();
    } else {
      await field.fill("I know nothing more about it. Decide by the spectra.");
      await button(/^(Send|Senden)$/).click();
    }
    await until("the end of the question", async () => (await state()) !== "asking");
  };

  await step("the example opens, the formula is entered", async () => {
    await page.getByRole("button", { name: /Try the example|Beispiel ausprobieren/ }).click();
    await page.locator(".chip").first().waitFor({ timeout: 60_000 });
    await page.getByRole("button", { name: /Leave the tour|Tour verlassen/ }).click();
    await page.locator(".formula").click();
    await page.locator(".formula").fill("C14H18O2");
    await page.keyboard.press("Enter");
  });

  await step("before anything is sent, the app says what, to whom, and asks", async () => {
    await page.getByRole("button", { name: /^(AI…|KI…)$/ }).click();
    const begin = page.getByRole("button", { name: /^(Start|Beginnen)$/ });
    await page.locator(".ai-kinds li").first().waitFor({ timeout: 30_000 });
    assert.ok(await begin.isDisabled(), "it can start without agreement");
    await shot(page, "consent");
    // Both lists lie above the buttons without scrolling: what is sent, and what is not.
    const buttons = await page.locator(".conclude-end").boundingBox();
    for (const list of [".ai-kinds", ".ai-keeps"]) {
      const box = await page.locator(list).boundingBox();
      assert.ok(box && buttons && box.y + box.height <= buttons.y, `${list} is not in sight`);
    }
    await page.locator(".ai-agree").click();
    await begin.click();
    await bar.waitFor({ timeout: 60_000 });
    return (await page.locator(".ai-bar").innerText()).split("\n")[0];
  });

  await step("the model is named, its instructions can be read, and the version is in the record", async () => {
    const model = bar.locator(".ai-model");
    const name = await model.innerText();
    await model.click();
    await page.locator(".ai-instructions-text .prose").waitFor();
    const words = await page.locator(".ai-instructions").innerText();
    const version = words.match(/\b[0-9a-f]{12}\b/)?.[0];
    assert.ok(version && words.includes(name), words.slice(0, 300));
    await shot(page, "instructions");
    await page.keyboard.press("Escape");
    await page.locator(".ai-instructions").waitFor({ state: "detached" });
    assert.ok(
      (await record()).some(line => line.includes(version)),
      "the version is not in the record",
    );
    return `${name}, ${version}`;
  });

  // The real one looks where it likes.
  if (!REAL) {
    await step("the window goes to the part of the spectrum the AI looks at, with a frame around it", async () => {
      await page.locator(".gaze-frame").waitFor({ timeout: 60_000 });
      const seen = (await page.locator(".plot-area").first().getAttribute("aria-label")) ?? "";
      const [from, to] = seen.match(/-?\d+\.\d/g)?.map(Number) ?? [];
      assert.ok(from > 35 && from < 45 && to < 14 && to > 5, seen);
      await shot(page, "looks");
      return seen;
    });
  }

  let place = "";
  let before = "";
  await step("it is watched, and paused when the correlations are there", async () => {
    // The view goes along with the AI, so the record tells how far it is.
    // Its reasons may speak of correlations long before there are any, so the line of the app counts.
    const there = async () => (await record()).some(line => /HMBC: \d+ (correlations?|Korrelation(en)?)\b/.test(line));
    for (const ends = Date.now() + 900_000; !(await there()); await sleep(100)) {
      assert.ok(Date.now() < ends, "no correlations after a quarter of an hour");
      // It may ask something before it gets that far.
      if ((await state()) === "asking") await answer();
      assert.ok(!(await over()), `the run ended before: ${(await bar.count()) ? await bar.innerText() : "no run"}`);
    }
    await button(/^(Pause|Anhalten)$/).click();
    await until("the pause", async () => (await state()) === "paused");
    await shot(page, "paused");
    // What was under way when the button was pressed comes to its end first.
    await sleep(2000);
    const steps = (await record()).length;
    await sleep(4000);
    assert.equal((await record()).length, steps, "something changed during the pause");
    await page.getByRole("tab", { name: /^(Correlations|Korrelationen)$/ }).click();
    const used = page.locator('.grid-cell[aria-label*="HMBC used"], .grid-cell[aria-label*="HMBC verwendet"]');
    await until("correlations in use", async () => (await used.count()) > 0);
    // One that names a single pair of atoms, so that it is the choice of this one correlation that is taken back.
    const names = await used.evaluateAll(cells => cells.map(c => [c.dataset.cell, c.getAttribute("aria-label")]));
    const plain = names.filter(([, name]) => !/several|mehreren|COSY|HSQC|bonds|Bindungen/.test(name));
    assert.ok(plain.length > 0, `no unambiguous correlation among ${JSON.stringify(names.slice(0, 5))}`);
    [place, before] = plain[Math.floor(plain.length / 2)];
    return before;
  });

  const cell = () => page.locator(`.grid-cell[data-cell="${place}"]`);
  await step("a person holds one correlation back, and the AI goes on", async () => {
    await cell().click();
    await page.getByRole("button", { name: /^(Hold back|Zurückhalten)$/ }).click();
    await until("the change", async () =>
      /held back|zurückgehalten/.test((await cell().getAttribute("aria-label")) ?? ""),
    );
    await shot(page, "changed");
    // Read before it goes on: the view follows the AI, and the table may be gone at once.
    const label = await cell().getAttribute("aria-label");
    await button(/^(Continue|Weiter)$/).click();
    return label;
  });

  await step("the AI goes on to the end", async () => {
    const ends = Date.now() + 1_800_000;
    let shots = 0;
    for (let n = 0; Date.now() < ends && !(await over()); n++) {
      if ((await state()) === "asking") await answer();
      if (REAL && n % 20 === 10 && shots++ < 12) await shot(page, "working");
      await sleep(500);
    }
    assert.ok(await over(), "it did not end");
    await shot(page, "ended");
    const head = (await bar.innerText()).split("\n")[0];
    assert.equal(await state(), "finished", head);
    return head;
  });

  await step("what the person decided stands, and the AI has taken note of it", async () => {
    writeFileSync(join(folder, "record.txt"), (await record()).join("\n---\n"));
    await page.getByRole("tab", { name: /^(Correlations|Korrelationen)$/ }).click();
    const label = (await cell().getAttribute("aria-label")) ?? "";
    assert.match(label, /held back|zurückgehalten/, label);
    const lines = await record();
    // What it says about it comes after the change, by the two shifts or in words.
    const at = lines.findLastIndex(
      line => /^(HMBC|AI|KI)?.*(held back|zurückgehalten)/s.test(line) && !/^(AI|KI)\b/.test(line),
    );
    const [carbon, ...protons] = before.split(":")[0].match(/\d+\.\d+/g);
    const near = (x, digits) => Number(x).toFixed(digits).replace(".", "[.,]");
    const named = text =>
      new RegExp(near(carbon, 1)).test(text) && protons.some(p => new RegExp(near(p, 1).slice(0, -1)).test(text));
    const after = await page.locator('.record .spoken[data-by="ai"]').allInnerTexts();
    const said = after.filter(
      text => named(text) || /(hold|held|holding) back|zurückgehalten|zurückgestellt/i.test(text),
    );
    assert.ok(said.length > 0, "the AI never mentions it");
    return { step: lines[at], said: said.slice(0, 3) };
  });

  await step("behind a step is what was asked and answered, and looks stand between the steps", async () => {
    const looks = page.locator(".record .look");
    assert.ok((await looks.count()) > 0, "nothing it looked at is in the record");
    const own = page.locator('.record .step[data-who="ai"]').first();
    await own.locator(".twist").first().click();
    await own.locator(".details .twist").click();
    await own.locator(".exact").nth(1).waitFor();
    await shot(page, "details");
    const words = await own.locator(".details").innerText();
    await own.locator(".twist").first().click();
    return words.split("\n").filter(Boolean).slice(0, 6).join(" ");
  });

  await step("the published structure is on rank 1", async () => {
    await until("the order", async () => /ppm/.test(await page.locator(".candidate").first().innerText()), 120_000);
    const first = (await page.locator(".candidate svg").first().getAttribute("aria-label")) ?? "";
    assert.ok(first.includes(RIGHT), `first is ${first}`);
    await shot(page, "result");
    return `${(await page.locator(".remains-number").textContent())?.trim()}`;
  });

  await step("closing the window ends everything in order", async () => {
    assert.equal(await app.close(), 0);
    assert.deepEqual(app.problems, []);
  });
}
