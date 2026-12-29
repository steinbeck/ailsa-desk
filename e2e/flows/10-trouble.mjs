/**
 * Everything that can go wrong, brought about on purpose: what the app says, and that nothing is lost.
 *
 * Each case notes the sentence a person reads and what is still there afterwards. The cases with an AI need the stand-in
 * for Claude Code (`--stand-ins`); without it they are left out and the others still run.
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, copyFileSync, fstatSync, mkdtempSync, openSync, readFileSync, statSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { endCore, sleep, until } from "../lib/app.mjs";

export const title = "What can go wrong is explained, and nothing is lost";

const lines = text =>
  text
    .split("\n")
    .map(l => l.trim())
    .filter(Boolean);

export default async function flow({ start, step, shot, program, python, example, standIn }) {
  const app = await start();
  const { page } = app;
  const folder = mkdtempSync(join(tmpdir(), "Störfälle "));
  const tab = name => page.getByRole("tab", { name }).click();
  const button = name => page.getByRole("button", { name });
  const headline = async () => (await page.locator(".remains-number").textContent())?.trim() ?? "";
  /** What the column on the right says about the result. */
  const verdict = async () => lines(await page.locator(".remains").innerText()).join(" ");

  /** Files reach the app like after a double click: the system starts it once more, and the running one takes them over. */
  const open = async path => {
    if (!app.child) return app.offer(path);
    const other = spawn(program, [`--user-data-dir=${app.data}`, path], { stdio: "ignore" });
    assert.equal(await new Promise(done => other.once("exit", done)), 0);
  };

  /** What a person would count to see whether everything is still there. */
  const inventory = async () => {
    await tab(/^(Spectra|Spektren)$/);
    const spectra = await page.locator(".chip").count();
    await tab(/^(Correlations|Korrelationen)$/);
    return {
      atoms: await page.locator(".atom-row").count(),
      correlations: await page
        .locator('.grid-cell[aria-label*="HMBC"], .grid-cell[aria-label*="COSY"], .grid-cell[aria-label*="HSQC"]')
        .count(),
      steps: await page.locator(".record .step").count(),
      spectra,
    };
  };
  const kept = (before, now, what = ["atoms", "correlations", "spectra"]) => {
    for (const part of what) assert.equal(now[part], before[part], `${part}: ${before[part]} before, ${now[part]} now`);
    assert.ok(now.steps >= before.steps, `steps: ${before.steps} before, ${now.steps} now`);
    return `${now.atoms} atoms, ${now.correlations} correlations, ${now.spectra} spectra, ${now.steps} steps`;
  };

  const undo = async times => {
    for (let i = 0; i < times; i++) {
      await button(/^(Undo|Rückgängig)$/).click();
      await sleep(300);
    }
  };
  const redo = async times => {
    for (let i = 0; i < times; i++) {
      await button(/^(Redo|Wiederholen)$/).click();
      await sleep(300);
    }
  };
  const settled = () =>
    until(
      "the end of the search",
      async () => !/Searching|Suche läuft/.test(await headline()) && (await headline()) !== "",
      60_000,
    );

  let base;
  await step("the example is worked through until a few structures are left", async () => {
    await button(/Try the example|Beispiel ausprobieren/).click();
    await page.locator(".chip").first().waitFor({ timeout: 60_000 });
    await button(/Leave the tour|Tour verlassen/).click();
    await page.locator(".formula").click();
    await page.locator(".formula").fill("C14H18O2");
    await page.keyboard.press("Enter");
    const guide = page.locator(".guide");
    const offered = name => guide.getByRole("button", { name });
    const press = async name => {
      await offered(name).click();
      await sleep(500);
    };
    await offered(/8 × (noise|Rauschen)/).waitFor({ timeout: 30_000 });
    await press(/8 × (noise|Rauschen)/);
    for (let i = 0; i < 5 && (await offered(/impurity|Verunreinigung/).count()) > 0; i++)
      await press(/impurity|Verunreinigung/);
    await press(/Propose atoms|Atome vorschlagen/);
    await press(/COSY/);
    await press(/HMBC/);
    await sleep(500);
    await settled();
    base = { ...(await inventory()), headline: await headline() };
    await shot(page, "base");
    return `${await headline()}; ${JSON.stringify(base)}`;
  });

  /** A cell of the table of correlations, by its two shifts. */
  const cell = (carbon, proton) => page.locator(`.grid-cell[aria-label*="${carbon}"][aria-label*="${proton}"]`).first();
  /** Limits of the count that follows every change, set where a person sets them. */
  const limits = async (seconds, structures) => {
    await page.keyboard.press("ControlOrMeta+,");
    await tab(/^(Search for structures|Struktursuche)$/);
    for (const [name, value] of [
      [/^(Stop after|Beenden nach)$/, seconds],
      [/^(Stop at this many structures|Beenden bei so vielen Strukturen)$/, structures],
    ]) {
      const field = page.locator(".settings-page").getByRole("textbox", { name }).first();
      await field.fill(String(value));
      await field.press("Tab");
      await sleep(200);
    }
    await page.keyboard.press("Escape");
  };
  /** Undone and done again, the result has to be the one from before. */
  const asBefore = async () => {
    await sleep(500);
    await settled();
    assert.equal(await headline(), base.headline);
    return kept(base, await inventory());
  };

  await step("no structure fits: a coupling over four bonds counts as one over three", async () => {
    await tab(/^(Correlations|Korrelationen)$/);
    await cell("163.11", "0.93").click();
    await page
      .locator(".link-bar")
      .getByRole("button", { name: /^(Use|Benutzen|Verwenden)$/ })
      .click();
    await until("the outcome", async () => /No structure fits|Keine Struktur passt/.test(await headline()));
    const says = await verdict();
    await tab(/^(Doubts|Zweifel)$/);
    // The app finds the entry itself, and it is the one that was changed.
    const culprit = page.locator(".culprits li").first();
    await culprit.waitFor({ timeout: 60_000 });
    const found = lines(await culprit.innerText())[0];
    assert.match(found, /0\.93.*163\.11/);
    await shot(page, "nothing-fits");
    await undo(1);
    return { says, found, kept: await asBefore() };
  });

  await step("a flood of structures: only the neighbours are known", async () => {
    await undo(1);
    await until("the limit", async () => /^(At least|Mindestens) /.test(await headline()), 60_000);
    const says = await verdict();
    await shot(page, "flood");
    await redo(1);
    return { says, kept: await asBefore() };
  });

  await step("the time is over before the search is", async () => {
    await limits(1, 50_000);
    await undo(2);
    await until("the end of the time", async () => /1 s/.test(await headline()), 60_000);
    const says = await verdict();
    await shot(page, "time");
    await redo(2);
    await limits(8, 3000);
    return { says, kept: await asBefore() };
  });

  const bar = page.locator(".ai-bar");
  const state = () => bar.getAttribute("data-state");
  const spoken = async () => lines(await page.locator(".ai-bar .ai-words").innerText()).join(" ");
  /** What the AI does before something happens to it: one of its steps has to survive. */
  const work = [
    { text: "I look at the case first." },
    { call: "case_look", input: {} },
    { call: "notes_add", input: { text: "The methyl at 0.93 needs a second look.", about: null } },
  ];
  const ending = error => ({
    result: { is_error: true, stop_reason: "stop_sequence", terminal_reason: "api_error", ...error },
  });
  const begin = async turn => {
    standIn.play({ turns: [turn] });
    await button(/^(AI…|KI…)$/).click();
    await page.locator(".conclude-end").waitFor();
    const start = button(/^(Start|Beginnen)$/);
    const agree = page.locator(".ai-agree");
    await until("what would be sent", async () => (await agree.count()) > 0 || !(await start.isDisabled()));
    if (await agree.count()) await agree.click();
    await start.click();
    await bar.waitFor();
  };
  /** The run goes on from where it stopped, and ends well. */
  const goOn = async () => {
    standIn.play({ turns: [[{ call: "case_look", input: {} }, { text: "Done." }]] });
    await bar.getByRole("button", { name: /^(Continue|Weiter)/ }).click();
    await until("the end of the run", async () => (await state()) === "finished", 30_000);
    await bar.getByRole("button", { name: /^(Put aside|Beiseitelegen)$/ }).click();
  };
  const fails = (what, name, expected, turn) =>
    step(what, async () => {
      const before = await inventory();
      await begin([...work, ...turn]);
      let retry;
      if (name === "offline") {
        await until("the new attempt", async () => /again|Neuer Versuch/.test(await spoken()));
        retry = await spoken();
      }
      await until("the end of the run", async () => (await state()) === expected, 30_000);
      const says = await spoken();
      await shot(page, name);
      const after = await inventory();
      assert.ok(after.steps > before.steps, "the step of the AI is gone");
      const still = kept(before, after);
      await goOn();
      return { ...(retry ? { retry } : {}), says, kept: still };
    });

  if (standIn) {
    await fails("the network is gone while an AI works", "offline", "offline", [
      {
        line: {
          type: "system",
          subtype: "api_retry",
          attempt: 1,
          max_retries: 10,
          retry_delay_ms: 1500,
          error: "unknown",
          error_status: null,
        },
      },
      { wait_ms: 2500 },
      ending({ api_error_status: null, api_error: "connection_failed", result: "API Error: Connection refused" }),
    ]);
    await fails("the quota is used up", "quota", "quota_used_up", [
      {
        line: {
          type: "rate_limit_event",
          rate_limit_info: {
            status: "rejected",
            resetsAt: Math.round(Date.now() / 1000) + 3 * 86_400,
            rateLimitType: "seven_day",
          },
        },
      },
      ending({ api_error_status: 429, api_error: "usage_limit_reached", result: "You've hit your weekly limit" }),
    ]);
    await fails("the model refuses", "refusal", "refused", [
      {
        line: {
          type: "system",
          subtype: "model_refusal_no_fallback",
          api_refusal_category: "bio",
          api_refusal_explanation: null,
        },
      },
      { result: { is_error: true, stop_reason: "refusal", terminal_reason: "api_error" } },
    ]);
  } else await step("network, quota and refusal are left out", () => "there is no stand-in for Claude Code");

  await step("the core dies in the middle of the work", async () => {
    const before = await inventory();
    if (standIn) {
      await begin([...work, { wait_ms: 60_000 }]);
      await until("the step of the AI", async () => (await page.locator(".record .step").count()) >= before.steps + 2);
      await sleep(500);
    }
    const there = await inventory();
    await endCore(app);
    await page.locator("main.start h1").waitFor();
    const says = lines(await page.locator("main.start").innerText())
      .slice(0, 2)
      .join(" ");
    await shot(page, "crash");
    if (app.child) await button(/^(Restart|Neu starten)$/).click();
    else await app.again();
    const offer = page.locator(".interrupted");
    await offer.waitFor({ timeout: 60_000 });
    const offers = lines(await offer.innerText()).join(" ");
    await shot(page, "crash-offer");
    await offer.getByRole("button").click();
    await page.locator(".atom-row").first().waitFor({ timeout: 30_000 });
    await until("the result", async () => (await headline()) === base.headline, 60_000);
    const still = kept(there, await inventory());
    let run;
    if (standIn) {
      assert.equal(await state(), "interrupted");
      run = await spoken();
      await goOn();
    }
    return { says, offers, ...(run ? { run } : {}), kept: still };
  });

  await step("a folder with empty files and a shortened one", async () => {
    const before = await inventory();
    const measured = join(folder, "Messung");
    const damage = [
      "import sys, zipfile, pathlib",
      "source, target = sys.argv[1], pathlib.Path(sys.argv[2])",
      "with zipfile.ZipFile(source) as z: z.extractall(target)",
      "for name in ('acqus', 'pdata/1/procs'): next(target.glob('*/3/' + name)).write_bytes(b'')",
      "cut = next(target.glob('*/6/ser')); cut.write_bytes(cut.read_bytes()[:700000])",
    ].join("\n");
    execFileSync(python, ["-c", damage, example, measured]);
    await open(measured);
    const unread = page.locator(".not-read");
    await tab(/^(Spectra|Spektren)$/);
    await unread.waitFor({ timeout: 60_000 });
    await unread.click();
    const says = lines(await page.locator(".not-read-list").innerText()).join(" ");
    await shot(page, "damaged-spectra");
    await page.keyboard.press("Escape");
    // The shortened one opens, and the app says that it is not whole: a missing signal would mean nothing there.
    await page.locator(".chip").filter({ hasText: "HMBC (2)" }).click();
    const incomplete = page.getByText(/increments are in the file|Inkrementen sind in der Datei/).first();
    await incomplete.waitFor({ timeout: 30_000 });
    const shortened = (await incomplete.innerText()).trim();
    // The map itself is drawn a moment later.
    await sleep(1000);
    await shot(page, "shortened-spectrum");
    const after = await inventory();
    // Five of the six open, what was there before stays.
    assert.equal(after.spectra, before.spectra + 5, "the other spectra are not all open");
    return { says, shortened, kept: kept(before, after, ["atoms", "correlations"]) };
  });

  await step("a project file with two destroyed stretches", async () => {
    const before = await inventory();
    const project = join(folder, "Probe.ailsadesk");
    await app.save(project);
    await until("the project file", () => statSync(project).size > 0);
    await sleep(1500);
    const broken = join(folder, "Beschädigt.ailsadesk");
    copyFileSync(project, broken);
    const file = openSync(broken, "r+");
    const { size } = fstatSync(file);
    // As a failing stick leaves them: one near the beginning, one in the middle.
    writeSync(file, Buffer.alloc(3000, 0x5a), 0, 3000, 12_288);
    writeSync(file, Buffer.alloc(9000, 0x5a), 0, 9000, Math.round(size * 0.55));
    closeSync(file);
    const print = path => createHash("sha256").update(readFileSync(path)).digest("hex");
    const as = print(broken);
    await open(broken);
    const news = page.locator(".notice-line").filter({ hasText: /damaged file|beschädigten Datei/ });
    await news.waitFor({ timeout: 60_000 });
    const says = lines(await news.innerText())[0];
    await shot(page, "damaged-project");
    const still = kept(before, await inventory());
    assert.equal(print(broken), as, "the damaged file was changed");
    // The list of the spectra is whole, what was measured is not: the app says so, and the file before the damage has it.
    return { says, kept: still, lost: "the imported files themselves, in this damaged copy" };
  });

  if (!app.child) return;

  await step("closing the window ends everything in order", async () => {
    assert.equal(await app.close(), 0);
    assert.deepEqual(app.problems, []);
  });
}
