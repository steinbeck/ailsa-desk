/** Open the example that comes with the app, look at every spectrum, and hold the drawing against known shifts. */
import assert from "node:assert/strict";
import { sleep, until } from "../lib/app.mjs";
import { baseline, Picture, readPlot, summitNear } from "../lib/plot.mjs";

export const title = "The example: every spectrum, positions of the signals, zoom";

/** 13C shift and shifts of the protons on it, from the evaluation by hand (crates/desk-app/tests/example.rs). */
const CARBONS = [199.95, 163.11, 142.8, 117.32, 107.2, 57.93, 47.54, 38.13, 30.73, 29.43, 28.54, 19.7, 17.83, 14.57];
const CROSS = [
  [142.8, 7.312],
  [107.2, 6.639],
  [38.13, 1.83],
  [30.73, 1.447],
  [29.43, 2.854],
  [19.7, 1.08],
  [17.83, 0.93],
  [14.57, 0.856],
];

async function choose(page, name) {
  await page.locator(".chip", { hasText: new RegExp(`^${name}$`) }).click();
  await until(`the drawing of ${name}`, async () => (await page.locator(".plot-frame .plot-area").count()) === 1);
  await sleep(900);
}

/** Largest distance in pixels between the lines of the 13C spectrum and where the axis says they belong. */
async function carbonLines(page, shifts) {
  // Off the plot, or the line of the crosshair is taken for a signal.
  await page.mouse.move(5, 5);
  await sleep(200);
  const plot = await readPlot(page);
  const picture = await Picture.of(page);
  const background = picture.background(plot.area);
  const base = baseline(picture, plot.area, background);
  let worst = 0;
  // Lines closer together than this cannot be told apart in the picture.
  const alone = shifts.filter(s => CARBONS.every(c => c === s || Math.abs(plot.x.at(c) - plot.x.at(s)) > 6));
  for (const shift of alone) {
    const wanted = plot.x.at(shift);
    const found = summitNear(picture, plot.area, background, wanted, 4);
    assert.ok(found, `no line at ${shift} ppm`);
    assert.ok(base - found.y > 8, `nothing stands out at ${shift} ppm`);
    worst = Math.max(worst, Math.abs(found.x - wanted));
  }
  // The shifts were read by hand from a spectrum referenced a little differently (about 0.1 ppm). Seen from afar that is less
  // than a pixel, from close by it is several.
  const allowed = 1 + 0.15 / plot.x.perPixel;
  assert.ok(
    worst <= allowed,
    `a line is ${worst.toFixed(2)} px away from its place, allowed are ${allowed.toFixed(1)}`,
  );
  assert.ok(alone.length > 0, "no line stands alone");
  return `${alone.length} lines, at most ${worst.toFixed(2)} px off, ${plot.x.perPixel.toFixed(3)} ppm per pixel, allowed ${allowed.toFixed(1)} px`;
}

export default async function flow({ start, step, shot }) {
  let app;
  await step("the window is there and the core answers", async () => {
    app = await start();
    await shot(app.page, "start");
    return `${app.readyMs} ms`;
  });
  const { page } = app;

  await step("the example opens", async () => {
    const began = Date.now();
    await page.getByRole("button", { name: /Try the example|Beispiel ausprobieren/ }).click();
    await page.locator(".chip").first().waitFor({ timeout: 60_000 });
    const names = await page.locator(".chip").allTextContents();
    assert.deepEqual([...names].sort(), ["13C", "1H", "COSY", "DEPT-135", "HMBC", "HSQC"]);
    return `${Date.now() - began} ms`;
  });

  for (const name of ["1H", "13C", "DEPT-135", "COSY", "HSQC", "HMBC"]) {
    await step(`${name} is drawn`, async () => {
      await choose(page, name);
      const plot = await readPlot(page);
      const picture = await Picture.of(page);
      const marks = picture.marks(plot.area, picture.background(plot.area)).length;
      await shot(page, name);
      assert.equal(
        await page.locator(".plot .attention, .plot-frame .attention").count(),
        0,
        "the app reports a problem",
      );
      assert.ok(marks > 300, `only ${marks} pixels with ink`);
      return `${marks} pixels with ink`;
    });
  }

  await step("the lines of the 13C spectrum are where their shifts are", async () => {
    await choose(page, "13C");
    return carbonLines(page, CARBONS);
  });

  await step("the cross-peaks of the HSQC are where carbon and proton meet", async () => {
    await choose(page, "HSQC");
    const plot = await readPlot(page);
    const picture = await Picture.of(page);
    const background = picture.background(plot.area);
    const far = [];
    for (const [c, h] of CROSS) {
      // Two measurements of the same sample differ by a few hundredths of a ppm in 1H and some tenths in 13C.
      const [rx, ry] = [0.05 / plot.x.perPixel + 3, 0.6 / plot.y.perPixel + 3];
      const [x, y] = [plot.x.at(h), plot.y.at(c)];
      const marks = picture.marks({ x: x - rx, y: y - ry, width: 2 * rx, height: 2 * ry }, background);
      if (marks.length === 0) far.push(`${c}/${h}`);
    }
    assert.deepEqual(far, [], "cross-peaks missing");
    // The counter-check: where no cross-peak belongs, there is none.
    const empty = picture.marks({ x: plot.x.at(5.5) - 6, y: plot.y.at(90) - 6, width: 12, height: 12 }, background);
    assert.equal(empty.length, 0, "ink where nothing should be");
    return `${CROSS.length} cross-peaks`;
  });

  await step("zooming with wheel and frame keeps the lines at their shifts", async () => {
    await choose(page, "13C");
    const before = await readPlot(page);
    // Pointer events carry whole pixels, so the place is a whole one from the start.
    const at = [Math.round(before.x.at(142.8)), Math.round(before.area.y + before.area.height * 0.6)];
    const under = 142.8 + (before.x.at(142.8) - at[0]) * before.x.perPixel;
    await page.mouse.move(...at);
    await page.keyboard.down("ControlOrMeta");
    for (let i = 0; i < 4; i++) await page.mouse.wheel(0, -240);
    await page.keyboard.up("ControlOrMeta");
    await sleep(700);
    const wheel = await readPlot(page);
    assert.ok(
      wheel.x.perPixel < before.x.perPixel / 3,
      `only ${(before.x.perPixel / wheel.x.perPixel).toFixed(1)}-fold`,
    );
    const moved = wheel.x.at(under) - at[0];
    assert.ok(Math.abs(moved) < 1.5, `the point under the pointer moved by ${moved.toFixed(1)} px`);
    await carbonLines(page, [142.8]);
    await shot(page, "wheel-zoom");
    await page.getByRole("button", { name: /Show all|Alles zeigen/ }).click();
    await sleep(500);
    const all = await readPlot(page);
    const y = all.area.y + all.area.height * 0.5;
    await page.mouse.move(all.x.at(45), y);
    await page.mouse.down();
    await page.mouse.move(all.x.at(10), y + 60, { steps: 12 });
    await page.mouse.up();
    await sleep(700);
    const said = await carbonLines(
      page,
      CARBONS.filter(c => c < 42),
    );
    await shot(page, "frame-zoom");
    return said;
  });

  await step("closing the window ends everything in order", async () => {
    const how = await app.close();
    assert.equal(how, 0);
    assert.match(app.log(), /ends\s*$/);
    assert.deepEqual(app.problems, []);
    const complaints = app
      .log()
      .split("\n")
      .filter(l => /page:|page gone|core lost|refused|unexpected/.test(l));
    assert.deepEqual(complaints, []);
  });
}
