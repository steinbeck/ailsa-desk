/**
 * How fast the app is: until it can be used, until a spectrum is visible, how evenly a large 2D spectrum moves, and whether
 * anything blocks the window. The figures are in `speed.json` and in docs/dev/performance.md.
 *
 * The goals are those of the feature list. Machines without a graphics card or with two slow cores miss some of them without
 * the app being at fault; there the flow only fails when a goal is missed by far.
 *
 * A rented computer now and then stops for a third of a second, whatever the app is doing. So when a part of the work blocks the
 * window for longer than allowed, everything is played twice more with a fresh app, and the middle one of three values counts
 * for each part. A part that is really slow is slow every time. All values are in the record.
 */
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { cpus } from "node:os";
import { join } from "node:path";
import { sleep, until } from "../lib/app.mjs";

export const title = "Speed";

const GOAL = { usable: 2000, line: 200, block: 100, frame: 1000 / 60 };
/** Rented computers share their processors with others. */
const PATIENCE = process.env.CI ? 3 : 1;

/** What a block may last here. */
const LIMIT = GOAL.block * PATIENCE;

const median = list => [...list].sort((a, b) => a - b)[Math.floor(list.length / 2)] ?? 0;
const round = x => Math.round(x * 10) / 10;

/** Plays everything once. `work` holds the longest block of each part. */
async function play({ start, step, shot }) {
  const app = await start();
  const { page } = app;
  // How long the thread of the page was busy, and how much of that it computed. The rest it waited: for the graphics, or for
  // its turn on the processor.
  const devtools = await page.context().newCDPSession(page);
  await devtools.send("Performance.enable");
  const clock = async () => {
    const { metrics } = await devtools.send("Performance.getMetrics");
    const of = name => (metrics.find(m => m.name === name)?.value ?? 0) * 1000;
    return { busy: of("TaskDuration"), computed: of("ThreadTime") };
  };
  const figures = {
    computer: `${process.platform} ${process.arch}, ${cpus()[0]?.model.trim()}, ${cpus().length} threads`,
  };

  /** Blocks since the last question: how long, and which script the browser holds responsible. */
  const blocks = () =>
    page.evaluate(() => {
      const list = window.blocks.splice(0);
      return list.map(b => ({ ms: Math.round(b.ms), by: b.by, drawing: Math.round(b.drawing) }));
    });
  const guide = page.locator(".guide");
  const press = async name => {
    await guide.getByRole("button", { name }).first().click();
    await sleep(500);
  };
  const offered = name => guide.getByRole("button", { name }).count();
  const left = async () => (await page.locator(".remains-number").textContent())?.trim() ?? "";
  const settled = () =>
    until("the search that follows every change", async () =>
      /^[\d\s.,]+\s?(structures?|Struktur(en)?)$/.test(await left()),
    );

  await step("the window can be used", async () => {
    const page_ = await page.evaluate(() => ({
      origin: performance.timeOrigin,
      usable: performance.getEntriesByName("usable")[0]?.startTime,
    }));
    assert.ok(page_.usable, "the page does not say when it was ready");
    figures.usable = Math.round(page_.origin + page_.usable - (app.began ?? page_.origin));
    figures.page = Math.round(page_.usable);
    assert.ok(figures.usable < GOAL.usable * PATIENCE, `${figures.usable} ms`);
    return `${figures.usable} ms after the start, ${figures.page} ms of them in the page`;
  });

  await page.evaluate(() => {
    window.blocks = [];
    new PerformanceObserver(list => {
      for (const e of list.getEntries()) {
        const longest = [...(e.scripts ?? [])].sort((a, b) => b.duration - a.duration)[0];
        window.blocks.push({
          ms: e.blockingDuration + 50,
          by: longest
            ? `${longest.invoker || longest.name} ${longest.sourceFunctionName} ${Math.round(longest.duration)} ms`
            : "no script",
          /** From the start of style and layout to the end of the frame. */
          drawing: e.renderStart ? e.startTime + e.duration - e.renderStart : 0,
          at: e.startTime,
        });
      }
    }).observe({ type: "long-animation-frame", buffered: true });
  });
  await sleep(1500);
  // What happened before the window could be used is part of the start, everything since then is a block.
  figures.start = await page.evaluate(() => {
    const usable = performance.getEntriesByName("usable")[0].startTime;
    const since = window.blocks.splice(0).filter(b => b.at > usable);
    return since.map(b => ({ ms: Math.round(b.ms), by: b.by, after: Math.round(b.at - usable) }));
  });
  const work = {};
  for (const b of figures.start) if (b.ms > (work.start?.ms ?? 0)) work.start = b;
  let before = await clock();
  /** Keeps the longest block of a part of the work. */
  const worst = async part => {
    await sleep(120);
    const list = await blocks();
    const now = await clock();
    const busy = Math.round(now.busy - before.busy);
    const computed = Math.round(now.computed - before.computed);
    before = now;
    const top = list.sort((a, b) => b.ms - a.ms)[0];
    if (top && top.ms > (work[part]?.ms ?? 0)) work[part] = { ...top, busy, computed };
    return top ? `longest block ${top.ms} ms (${top.by})` : "nothing over 50 ms";
  };

  // "Nothing over 50 ms" is worth something only if a block would have been seen.
  await step("a block made on purpose is noticed", async () => {
    await page.evaluate(
      () =>
        new Promise(done => {
          requestAnimationFrame(() => {
            const until = performance.now() + 120;
            while (performance.now() < until);
            document.body.style.setProperty("--measured", "1");
            done();
          });
        }),
    );
    await sleep(300);
    const seen = await blocks();
    figures.control = seen.map(b => b.ms);
    assert.ok(
      seen.some(b => b.ms >= 110),
      `120 ms of work gave ${JSON.stringify(seen)}`,
    );
    return `120 ms on purpose, measured ${Math.max(...figures.control)} ms`;
  });

  await step("opening the example", async () => {
    const began = Date.now();
    await page.getByRole("button", { name: /Try the example|Beispiel ausprobieren/ }).click();
    await page.locator(".chip").first().waitFor({ timeout: 60_000 });
    figures.import = Date.now() - began;
    await page.getByRole("button", { name: /Leave the tour|Tour verlassen/ }).click();
    await sleep(500);
    return `${figures.import} ms, ${await worst("import")}`;
  });

  /** From the click on its name until the lines are on the screen. */
  const show = name =>
    page.evaluate(async name => {
      const chip = [...document.querySelectorAll(".chip")].find(c => c.textContent === name);
      const id = chip.dataset.spectrum;
      const began = performance.now();
      chip.click();
      const drawn = () => performance.getEntriesByName(`drawn ${id}`).find(m => m.startTime >= began);
      while (!drawn()) {
        if (performance.now() - began > 20_000) throw new Error(`${name} is not drawn`);
        await new Promise(requestAnimationFrame);
      }
      // The picture of this frame reaches the screen with the next one.
      const at = await new Promise(requestAnimationFrame);
      return Math.max(at, drawn().startTime) - began;
    }, name);

  await step("spectra are visible", async () => {
    figures.first = {};
    figures.again = {};
    for (const name of ["1H", "DEPT-135", "13C", "COSY", "HSQC", "HMBC"]) {
      figures.first[name] = Math.round(await show(name));
      await sleep(250);
    }
    for (const name of ["1H", "DEPT-135", "13C", "COSY", "HSQC", "HMBC"]) {
      figures.again[name] = Math.round(await show(name));
      await sleep(150);
    }
    const lines = ["1H", "DEPT-135", "13C"].map(n => figures.first[n]);
    const said = `first time ${JSON.stringify(figures.first)}, again ${JSON.stringify(figures.again)} ms; ${await worst("spectra")}`;
    assert.ok(Math.max(...lines) < GOAL.line * PATIENCE, said);
    return said;
  });

  await step("solving the example", async () => {
    await page.locator(".formula").click();
    await page.locator(".formula").fill("C14H18O2");
    await page.keyboard.press("Enter");
    await until("the question about the lines", async () => (await offered(/8 × (noise|Rauschen)/)) === 1);
    await worst("formula");
    await press(/8 × (noise|Rauschen)/);
    await worst("picking");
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
    await worst("atoms");
    await press(/COSY/);
    await press(/HMBC/);
    await settled();
    await page.locator(".candidate strong").first().waitFor({ timeout: 120_000 });
    await worst("correlations and candidates");
    if ((await offered(/Yes, bond it|Ja, mit/)) > 0) await press(/Yes, bond it|Ja, mit/);
    await settled();
    for (const view of [
      /^(Correlations|Korrelationen)$/,
      /Doubts|Zweifel/,
      /^(Compare|Vergleich)$/,
      /^(Spectra|Spektren)$/,
    ]) {
      await page.getByRole("tab", { name: view }).first().click();
      await sleep(700);
      await worst(`view ${view.source.match(/[A-Z]\w+/)[0]}`);
    }
    await page.getByRole("button", { name: /Conclude…|Schluss ziehen…/ }).click();
    await sleep(600);
    await page.getByRole("button", { name: /Record conclusion|Schluss festhalten/ }).click();
    await page.locator(".conclusion").waitFor({ timeout: 60_000 });
    await worst("conclusion");
    return (
      Object.entries(work)
        .map(([part, b]) => `${part} ${b.ms} ms`)
        .join(", ") || "nothing over 50 ms"
    );
  });

  await step("a map of 2048 × 2048 points moves", async () => {
    await page.locator(".chip", { hasText: /^HMBC$/ }).click();
    await page.getByRole("button", { name: /^(Details|Einzelheiten)$/ }).click();
    await page.getByRole("tab", { name: /^(Processing|Verarbeitung)$/ }).click();
    const panel = page.locator(".workbench");
    const began = await page.evaluate(() => performance.now());
    // The panel offers no more than eight times the recorded points, and this HMBC has 128 rows. So the command goes to the
    // core as the page would send it; that the map really has this size is read from the panel afterwards.
    await page.evaluate(async () => {
      const shell = window.ailsaDesk ?? (await import("/src/core/transport.ts")).shell;
      const chip = [...document.querySelectorAll(".chip")].find(c => c.textContent === "HMBC");
      const dimension = {
        window: { shape: "sine", ssb: 2 },
        size: 2048,
        phase0: 0,
        phase1: 0,
        pivot: 0,
        magnitude: true,
      };
      const recipe = { dims: [dimension, dimension], baseline: { method: "none" } };
      const command = { cmd: "spectrum.process", args: { spectrum: chip.dataset.spectrum, recipe } };
      const json = new TextEncoder().encode(
        JSON.stringify({ id: 2 ** 40, method: "run", params: { command, why: null } }),
      );
      const frame = new Uint8Array(json.length + 1);
      frame.set(json, 1);
      shell.send(frame);
    });
    await until("the new map", () =>
      page.evaluate(b => {
        const id = [...document.querySelectorAll(".chip")].find(c => c.textContent === "HMBC").dataset.spectrum;
        return performance.getEntriesByName(`drawn ${id}`).some(m => m.startTime > b);
      }, began),
    );
    await sleep(1200);
    figures.processing2048 = await worst("processing 2048 × 2048");
    for (const dimension of [/F2/, /F1/]) {
      await panel
        .getByRole("radio", { name: dimension })
        .or(panel.getByRole("button", { name: dimension }))
        .first()
        .click();
      await until(`2048 points in ${dimension.source}`, async () =>
        /2[\s.,]?048/.test(await panel.locator(".row button[aria-haspopup=listbox]").last().textContent()),
      );
    }
    await page.getByRole("button", { name: /^(Details|Einzelheiten)$/ }).click();
    await sleep(400);
    // One turn of the wheel or one glide of the trackpad in every frame, for two seconds each.
    const moved = await page.evaluate(async () => {
      const area = document.querySelector(".plot-area");
      const box = area.getBoundingClientRect();
      const at = {
        clientX: box.x + box.width * 0.55,
        clientY: box.y + box.height * 0.45,
        bubbles: true,
        cancelable: true,
      };
      const run = async (n, event) => {
        const times = [];
        for (let i = 0; i < n; i++) {
          area.dispatchEvent(new WheelEvent("wheel", { ...at, ...event(i) }));
          times.push(await new Promise(requestAnimationFrame));
        }
        return times.slice(1).map((t, i) => t - times[i]);
      };
      const zoom = await run(121, i => ({ deltaY: i < 60 ? -14 : 14, ctrlKey: true }));
      const pan = await run(121, i => ({ deltaX: i < 60 ? 6 : -6, deltaY: 3 }));
      const level = await run(121, i => ({ deltaY: i < 60 ? -9 : 9, altKey: true }));
      return { zoom, pan, level, pixels: [area.querySelector("canvas").width, area.querySelector("canvas").height] };
    });
    figures.map = { pixels: moved.pixels.join(" × ") };
    for (const how of ["zoom", "pan", "level"]) {
      const list = moved[how];
      const mean = list.reduce((s, x) => s + x, 0) / list.length;
      figures.map[how] = {
        fps: round(1000 / mean),
        median: round(median(list)),
        longest: round(Math.max(...list)),
        late: list.filter(x => x > GOAL.frame * 1.6).length,
        of: list.length,
      };
    }
    await worst("moving the map");
    await shot(page, "map");
    return JSON.stringify(figures.map);
  });

  figures.blocks = work;
  figures.renderer = await page.evaluate(() => {
    const gl = document.createElement("canvas").getContext("webgl2");
    const info = gl?.getExtension("WEBGL_debug_renderer_info");
    return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : "unknown";
  });

  await step("closing the window ends everything in order", async () => {
    assert.equal(await app.close(), 0);
    assert.deepEqual(app.problems, []);
  });
  return figures;
}

/** For each part the longest block of every round. Up to 50 ms nothing is reported, so that is what a missing one counts. */
export function values(rounds) {
  const parts = new Set(rounds.flatMap(r => Object.keys(r.blocks)));
  return Object.fromEntries([...parts].map(part => [part, rounds.map(r => r.blocks[part]?.ms ?? 50)]));
}

export default async function flow(tools) {
  const rounds = [await play(tools)];
  const tooLong = () => Object.values(values(rounds)).some(list => list[0] > LIMIT);
  while (rounds.length < 3 && tooLong()) {
    const again = `round ${rounds.length + 1}`;
    rounds.push(await play({ ...tools, step: (what, act) => tools.step(`${again}: ${what}`, act) }));
  }

  await tools.step("nothing blocks the window", async () => {
    const all = values(rounds);
    const [figures, ...more] = rounds;
    const record = {
      ...figures,
      limit: LIMIT,
      again: more.map(({ usable, page, blocks }) => ({ usable, page, blocks })),
    };
    if (tools.folder) writeFileSync(join(tools.folder, "speed.json"), `${JSON.stringify(record, null, 1)}\n`);
    else console.log(JSON.stringify(record, null, 1));
    const judged = Object.entries(all).sort((a, b) => median(b[1]) - median(a[1]));
    const said = judged
      .filter(([, list]) => Math.max(...list) > GOAL.block)
      .map(([part, list]) => `${part} ${list.join(", ")} ms`)
      .join("; ");
    const [slowest] = judged;
    assert.ok(!slowest || median(slowest[1]) <= LIMIT, `over ${LIMIT} ms in the middle of three rounds. ${said}`);
    const top = slowest ? `longest: ${slowest[0]}, ${median(slowest[1])} ms` : "nothing over 50 ms";
    return rounds.length > 1 ? `${top}, the middle of three rounds. ${said}` : top;
  });
}
