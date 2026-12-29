// Development only: 2D spectra of unusual sizes, written here with peaks at known points, read by the core and drawn with the
// graphics card and without. Each peak must show ink at the pixel worked out here, and nothing else may.
//   AILSA_DESK_PAGE=… node dev/check-maps.mjs [<folder for pictures>]
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { check, finish, start } from "./operate.mjs";

const out = process.argv[2];
// Rows and columns: an ordinary one, what Mnova, NMRPipe and TopSpin really write, then narrow and very long ones.
const SIZES = [
  [1024, 2048],
  [1640, 2048],
  [6554, 512],
  [1281, 512],
  [206, 512],
  [1000, 1023],
  [7, 4097],
  [300, 9001],
  [300, 20011],
];
const [HERTZ, EDGE, WIDTH] = [500, 10, 10];
const folder = mkdtempSync(join(tmpdir(), "maps-"));
const PLACES = [
  [0.12, 0.08],
  [0.35, 0.52],
  [0.71, 0.27],
  [0.9, 0.93],
];
const peaksOf = (rows, columns) => PLACES.map(([r, c]) => [Math.round(r * (rows - 1)), Math.round(c * (columns - 1))]);

/** A processed spectrum as TopSpin stores it. */
function write(name, rows, columns) {
  const place = join(folder, name, "pdata", "1");
  mkdirSync(place, { recursive: true });
  const file = o =>
    `##TITLE= x\n##JCAMPDX= 5.0\n${Object.entries(o)
      .map(([k, v]) => `##$${k}= ${v}\n`)
      .join("")}##END=\n`;
  const acquired = { SFO1: HERTZ, BF1: HERTZ, SW_h: WIDTH * HERTZ, NUC1: "<1H>", PULPROG: "<cosygpqf>", PARMODE: 1 };
  writeFileSync(join(folder, name, "acqus"), file({ ...acquired, TD: columns * 2 }));
  writeFileSync(join(folder, name, "acqu2s"), file({ ...acquired, TD: rows }));
  const processed = { SF: HERTZ, OFFSET: EDGE, SW_p: WIDTH * HERTZ, BYTORDP: 0, DTYPP: 0, NC_proc: 0, AXNUC: "<1H>" };
  writeFileSync(join(place, "procs"), file({ ...processed, SI: columns, XDIM: columns }));
  writeFileSync(join(place, "proc2s"), file({ ...processed, SI: rows, XDIM: rows }));
  const values = Int32Array.from({ length: rows * columns }, (_, i) => ((i * 48271) % 7) - 3);
  for (const [r, c] of peaksOf(rows, columns)) values[r * columns + c] = 100_000;
  writeFileSync(join(place, "2rr"), Buffer.from(values.buffer));
}
for (const [i, [rows, columns]] of SIZES.entries()) write(String(i + 1), rows, columns);

/** Middle of the extent of the ink around each expected place, and the number of pixels that belong to none. */
async function ink(page, expected, reach) {
  const png = (await page.locator(".plot-area").first().screenshot()).toString("base64");
  return page.evaluate(
    async ([png, expected, reach]) => {
      const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
      const context = new OffscreenCanvas(image.width, image.height).getContext("2d");
      context.drawImage(image, 0, 0);
      const { data, width, height } = context.getImageData(0, 0, image.width, image.height);
      const found = expected.map(() => null);
      let stray = 0;
      for (let y = 2; y < height - 2; y++)
        for (let x = 2; x < width - 2; x++) {
          const i = (y * width + x) * 4;
          if (data[i] + data[i + 1] + data[i + 2] > 690) continue;
          const k = expected.findIndex(([ex, ey]) => Math.abs(x - ex) < reach[0] && Math.abs(y - ey) < reach[1]);
          if (k < 0) {
            stray++;
            continue;
          }
          const [a, b, c, d] = found[k] ?? [x, x, y, y];
          found[k] = [Math.min(a, x), Math.max(b, x), Math.min(c, y), Math.max(d, y)];
        }
      return { stray, found: found.map(f => f && [(f[0] + f[1] + 1) / 2, (f[2] + f[3] + 1) / 2]) };
    },
    [png, expected, reach],
  );
}

for (const way of ["card", "computed"]) {
  const { browser, page } = await start();
  if (way === "computed") {
    await page.addInitScript(() => {
      const usual = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (kind, ...more) {
        return kind === "webgl2" ? null : usual.call(this, kind, ...more);
      };
    });
    await page.reload();
  }
  await page.waitForSelector(".start");
  const spectra = await page.evaluate(async folder => {
    const { request, run } = await import("/src/core/client.ts");
    const { allOf, useProject } = await import("/src/core/project.ts");
    await request("project.new");
    await run("data.import", { paths: [folder] });
    await new Promise(r => setTimeout(r, 1000));
    return allOf(useProject.getState().entities, "spectrum").map(s => ({ id: s.id, size: s.axes.map(a => a.size) }));
  }, folder);
  await page.addStyleTag({ content: ".overlay, .map-note { display: none !important }" });
  for (const [rows, columns] of SIZES) {
    const id = spectra.find(s => s.size[0] === rows && s.size[1] === columns)?.id;
    if (!id) {
      check(`${way}: ${rows} x ${columns} is read`, false);
      continue;
    }
    const peaks = peaksOf(rows, columns);
    // Whole, then a stretch of 41 points around the second peak, or all there are. Points lie in the middle of their width.
    const around = (at, size) => (size < 41 ? [-0.5, size - 0.5] : [at - 20, at + 20]);
    const views = [
      ["whole", [-0.5, columns - 0.5], [-0.5, rows - 0.5]],
      ["near", around(peaks[1][1], columns), around(peaks[1][0], rows)],
    ];
    for (const [name, x, y] of views) {
      // The app is asked which points it shows; where a peak then lies is worked out here.
      const shown = await page.evaluate(
        async ([id, near, x, y]) => {
          const views = await import("/src/spectrum/views.ts");
          const { indexAt, valueAt, whole } = await import("/src/spectrum/scale.ts");
          const { fetchSpectrum } = await import("/src/spectrum/data.ts");
          const { useProject } = await import("/src/core/project.ts");
          const { axes } = await fetchSpectrum(useProject.getState().entities.get(id));
          views.show(id, false);
          views.setLevel(id, 60);
          const span = (axis, s) => s.map(i => valueAt(axis, i));
          if (near) views.look(id, { x: span(axes[1], x), y: span(axes[0], y) }, false);
          await new Promise(r => setTimeout(r, 700));
          const seen = views.useViews.getState().seen[id];
          return [seen?.x ?? whole(axes[1]), seen?.y ?? whole(axes[0])].map((s, k) =>
            s.map(v => indexAt(axes[1 - k], v)),
          );
        },
        [id, name === "near", x, y],
      );
      const [width, height] = await page
        .locator(".plot-area")
        .first()
        .evaluate(e => [e.clientWidth, e.clientHeight]);
      const scale = [width / (shown[0][1] - shown[0][0]), height / (shown[1][1] - shown[1][0])];
      // The picture begins with the frame, one pixel wide.
      const expected = peaks
        .map(([r, c]) => [(c - shown[0][0]) * scale[0] + 1, (r - shown[1][0]) * scale[1] + 1])
        .filter(([px, py]) => px > 1 && px < width && py > 1 && py < height);
      const { stray, found } = await ink(page, expected, [Math.max(7, scale[0] * 1.3), Math.max(7, scale[1] * 1.3)]);
      const off = found.map((f, i) => (f ? Math.hypot(f[0] - expected[i][0], f[1] - expected[i][1]) : Infinity));
      const by = await page.locator(".plot-area canvas").evaluate(c => (c.dataset.computed ? "computed" : "card"));
      const allowed = Math.max(2, 0.12 * Math.max(...scale));
      check(
        `${way}: ${rows} x ${columns}, ${name}`,
        expected.length > 0 &&
          Math.max(...off) <= allowed &&
          stray === 0 &&
          by === (columns > 16384 ? "computed" : way),
        `${expected.length} peaks, at most ${Math.max(...off).toFixed(1)} px off, ${stray} stray pixels, drawn by: ${by}`,
      );
      if (out) await page.screenshot({ path: join(out, `${way}-${rows}x${columns}-${name}.png`) });
    }
  }
  if (way === "card") {
    // A driver that starts anew takes the card away.
    await page.evaluate(() => {
      const gl = document.querySelector(".plot-area canvas").getContext("webgl2");
      gl?.getExtension("WEBGL_lose_context")?.loseContext();
    });
    await page.waitForTimeout(600);
    check("the card is taken away: drawn all the same", (await page.locator("canvas[data-computed]").count()) === 1);
  }
  if (way === "computed") await finish(browser);
  else await browser.close();
}
