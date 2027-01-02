/**
 * What lies beside the spectra is taken without a question, and where something has to be asked, one question is open and not two:
 * that of the app first, then that of an AI.
 */
import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { ask, sleep, until } from "../lib/app.mjs";

export const title = "One formula counts without a question, and never are two questions open";

const SAMPLES = resolve(import.meta.dirname, "../../crates/spectro-io/tests/data/bruker");

/** A folder as people have them: numbered measurements, and beside them small text files. */
function sample(files, name = "sample 7") {
  const folder = join(mkdtempSync(join(tmpdir(), "Messung ")), name);
  mkdirSync(folder);
  for (const [number, from] of [
    ["1", "xwinnmr-fid/1"],
    ["2", "processed-little-endian/1"],
  ])
    cpSync(join(SAMPLES, from), join(folder, number), { recursive: true });
  for (const [file, content] of Object.entries(files)) writeFileSync(join(folder, file), content);
  return folder;
}

/** What an AI does here: it asks something, and then it asks for the formula while the app asks the same. */
const TURNS = {
  turns: [
    [
      { text: "I look at the case first." },
      { call: "ask_user", input: { question: "Was the sample isolated from a plant?" } },
      { call: "ask_user", input: { question: "What is the molecular formula?" } },
      { call: "case_look", input: {} },
      { text: "The formula is settled. I go on." },
    ],
  ],
};

export default async function flow({ start, step, shot, standIn }) {
  standIn?.play(TURNS);
  const app = await start();
  const { page } = app;
  const button = name => page.getByRole("button", { name });
  const field = page.locator(".formula");
  const question = page.locator(".formula-question, .ai-formula");
  const bar = page.locator(".ai-bar");
  const open = path => ask(page, "run", { command: { cmd: "data.import", args: { paths: [path] } } });
  /** Everything on show that waits for an answer, wherever it stands. The line of the guide is a suggestion and counts as well. */
  const questions = async () => {
    const seen = page.locator(".formula-question, .ai-formula, .ai-question, .visitor, .guide:has(button)");
    const texts = await seen.allInnerTexts();
    return texts.map(t => t.split("\n")[0].trim());
  };
  const alone = async what => {
    const all = await questions();
    assert.equal(all.length, 1, `open at once: ${all.join(" | ")}`);
    assert.match(all[0], what);
    return all[0];
  };
  const fresh = async () => {
    await ask(page, "project.new", null);
    await until(
      "an empty project",
      async () => (await field.inputValue()) === "" && !(await page.locator(".chip").count()),
    );
  };

  await step("a formula beside the spectra is in the field at once, with the file it is from", async () => {
    await button(/^(Start without spectra|Ohne Spektren beginnen)$/).click();
    await open(sample({ "molecularformula.txt": "C10H14O2\n", "notes.txt": "Measured on Monday." }));
    await until("the formula", async () => (await field.inputValue()) === "C₁₀H₁₄O₂");
    const from = await page.locator(".formula-from").innerText();
    assert.match(from, /molecularformula\.txt/);
    assert.equal(await question.count(), 0, "nothing is asked about it");
    await shot(page, "taken");
    return from.replaceAll("\n", " ");
  });

  await step("it can be removed, and then it is not offered again", async () => {
    await page.locator(".formula-from").getByRole("button").click();
    await until("the empty field", async () => (await field.inputValue()) === "");
    await sleep(400);
    assert.equal(await question.count(), 0);
    await alone(/molecular formula\?|Summenformel\?/);
    await shot(page, "removed");
  });

  await step("or replaced by typing another one", async () => {
    await button(/^(Undo|Rückgängig)$/).click();
    await until("the formula again", async () => (await field.inputValue()) === "C₁₀H₁₄O₂");
    await field.click();
    await field.fill("C9H10O");
    await page.keyboard.press("Enter");
    await until("the other formula", async () => (await field.inputValue()) === "C₉H₁₀O");
    await sleep(400);
    assert.equal(await question.count(), 0, "whoever types one has answered");
    assert.equal(await page.locator(".formula-from").count(), 0);
  });

  await step("files that disagree are asked about once, with every possibility", async () => {
    await fresh();
    await open(sample({ "formula.txt": "C10H16O2", "formula-old.txt": "C10H14O2" }));
    await question.waitFor();
    const words = await question.innerText();
    for (const part of ["C₁₀H₁₆O₂", "C₁₀H₁₄O₂", "formula.txt", "formula-old.txt"])
      assert.ok(words.includes(part), words);
    assert.equal(await field.inputValue(), "");
    const asked = await alone(/Which molecular formula is right|Welche Summenformel stimmt/);
    await shot(page, "which");
    return asked;
  });

  await step("the window that starts an AI puts this question first and alone", async () => {
    await button(/^(AI…|KI…)$/).click();
    await page.locator(".window .ai-formula").waitFor();
    await alone(/Which molecular formula is right|Welche Summenformel stimmt/);
    assert.equal(await button(/^(Start|Beginnen)$/).count(), 0, "it could be started without an answer");
    await shot(page, "first-this");
    await page
      .locator(".ai-formula")
      .getByRole("button", { name: /C₁₀H₁₆O₂/ })
      .click();
    await button(/^(Start|Beginnen)$/).waitFor();
    assert.equal(await question.count(), 0);
    await shot(page, "then-the-rest");
    await page.keyboard.press("Escape");
    assert.equal(await field.inputValue(), "C₁₀H₁₆O₂");
  });

  await step("files of the same name in two folders are told apart", async () => {
    await fresh();
    await open(sample({ "formula.txt": "C10H16O2" }, "sample 7"));
    await until("the first formula", async () => (await field.inputValue()) === "C₁₀H₁₆O₂");
    await open(sample({ "formula.txt": "C10H14O2" }, "sample 8"));
    await question.waitFor();
    assert.match(await question.innerText(), /sample 8/);
    await shot(page, "two-folders");
  });

  await step("an entry and a file that disagree: the entry stays until somebody decides", async () => {
    await fresh();
    await field.click();
    await field.fill("C9H10O");
    await page.keyboard.press("Enter");
    await open(sample({ "formula.txt": "C10H16O2" }));
    await question.waitFor();
    assert.equal(await field.inputValue(), "C₉H₁₀O");
    await alone(/Which molecular formula is right|Welche Summenformel stimmt/);
    await shot(page, "entry-or-file");
    await question.getByRole("button", { name: /C₉H₁₀O/ }).click();
    await question.waitFor({ state: "detached" });
    assert.equal(await field.inputValue(), "C₉H₁₀O");
  });

  if (standIn) {
    await step("without a formula the window that starts an AI has a field for it", async () => {
      await fresh();
      await open(sample({}));
      await page.locator(".chip").first().waitFor();
      await button(/^(AI…|KI…)$/).click();
      await page.locator(".ai-kinds li").first().waitFor({ timeout: 30_000 });
      await page
        .locator(".window")
        .getByPlaceholder(/C14H18O2/)
        .waitFor();
      await shot(page, "start-without-formula");
      // What cannot be a formula is explained where it was written.
      const own = page.locator(".window").getByPlaceholder(/C14H18O2/);
      await own.fill("C10H15O2");
      await page.locator(".ai-agree").click();
      await button(/^(Start|Beginnen)$/).click();
      await page.locator(".window .alarm").waitFor();
      assert.match(await page.locator(".window .alarm").innerText(), /C10H15O2/);
      await shot(page, "impossible-formula");
      await own.fill("");
      await page.locator(".ai-agree").click();
      await page.locator(".ai-agree").click();
      await button(/^(Start|Beginnen)$/).click();
      await until("the question of the AI", async () => (await bar.getAttribute("data-state")) === "asking");
      const asked = await alone(/AI asks|KI fragt/);
      await shot(page, "ai-asks");
      return asked;
    });

    await step("while the app asks, the AI does not, although it wants the same", async () => {
      await open(sample({ "formula.txt": "C10H16O2", "formula-old.txt": "C10H14O2" }));
      await question.waitFor();
      for (const end = Date.now() + 2500; Date.now() < end; await sleep(60))
        await alone(/Which molecular formula is right|Welche Summenformel stimmt/);
      await shot(page, "app-asks-ai-waits");
      await question.getByRole("button", { name: /C₁₀H₁₄O₂/ }).click();
      await until("the end of the run", async () => (await bar.getAttribute("data-state")) === "finished", 30_000);
      const record = await page.locator(".record").innerText();
      assert.ok(!record.includes("What is the molecular formula?"), "the AI asked all the same");
      await shot(page, "ai-went-on");
    });
  }

  await step("no error in the page", async () => {
    assert.deepEqual(app.problems, []);
    await app.close();
  });
}
