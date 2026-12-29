// Development only: what the scripts that operate the interface have in common. The page is `AILSA_DESK_PAGE` or the usual
// address of `npm run dev`; errors of the page count as failures.
import { chromium } from "@playwright/test";

export const ADDRESS = process.env.AILSA_DESK_PAGE ?? "http://127.0.0.1:5199/";

/** Contours are drawn with WebGL: by the graphics card of a Mac, in software where there is none, as in CI. */
export const DRAWING =
  process.platform === "darwin"
    ? ["--enable-gpu", "--use-angle=metal", "--ignore-gpu-blocklist"]
    : ["--ignore-gpu-blocklist", "--enable-unsafe-swiftshader"];

let failed = 0;
export function check(what, fine, detail = "") {
  if (!fine) failed++;
  console.log(`${fine ? "ok    " : "FAILED"} ${what}${detail === "" ? "" : `  (${detail})`}`);
}
export const near = (a, b, tolerance) => Math.abs(a - b) <= tolerance;

export async function start({ scheme = "light", locale = "en-GB", width = 1280, height = 800, ratio = 1 } = {}) {
  const browser = await chromium.launch({ args: DRAWING });
  const page = await (
    await browser.newContext({
      viewport: { width, height },
      colorScheme: scheme,
      locale,
      deviceScaleFactor: ratio,
    })
  ).newPage();
  page.on("console", m => m.type() === "error" && check("no error in the console", false, m.text()));
  page.on("pageerror", e => check("no error in the page", false, String(e)));
  await page.goto(ADDRESS);
  return { browser, page };
}

/** The example without the tour, which would stand in the way. */
export async function openExample(page) {
  await page.waitForSelector(".start");
  await page.evaluate(async () => (await import("/src/core/actions.ts")).openExample());
  await page.waitForSelector(".chip");
}

/** Shows one spectrum and waits for its picture. */
export async function choose(page, name) {
  await page.locator(".chip", { hasText: new RegExp(`^${name}$`) }).click();
  await page.waitForSelector(`.plot-frame[aria-label="${name}"] .plot-area canvas`);
  await page.waitForTimeout(250);
}

/**
 * Waits until something asked in the page is so. `page.waitForFunction` does not wait for an `async` condition: it takes
 * the promise itself for a yes.
 */
export async function until(page, condition, arg, { timeout = 30_000 } = {}) {
  const end = Date.now() + timeout;
  while (!(await page.evaluate(condition, arg))) {
    if (Date.now() > end) throw new Error(`Waited in vain for ${condition}`);
    await page.waitForTimeout(50);
  }
}

/** Waits until something stands still: the same text at the same place for a while. */
export async function steady(what, { still = 300, timeout = 15_000 } = {}) {
  const end = Date.now() + timeout;
  let last = "";
  let since = Date.now();
  while (Date.now() - since < still) {
    if (Date.now() > end) throw new Error(`does not come to rest: ${last}`);
    // Drawn again in between, it may be gone for a moment.
    const now = JSON.stringify([await what.boundingBox({ timeout }), await what.textContent({ timeout })]);
    if (now !== last) {
      last = now;
      since = Date.now();
    }
    await what.page().waitForTimeout(30);
  }
}

/**
 * Opens the form of an atom with the pencil in its row. The pencil shows only while the pointer is over the row or the focus in
 * it. If the list moves away under the pointer, for example because the line at the top gets a second line, it is gone and waiting
 * for it does not help; so pointing and pressing are repeated together. A pencil that never shows, or a form that does not open, is
 * a failure all the same. `by`: "hover" or "focus".
 */
export async function openAtom(row, by = "hover", { timeout = 15_000 } = {}) {
  const form = row.page().locator("form.form");
  const end = Date.now() + timeout;
  for (let tries = 1; ; tries++) {
    try {
      await steady(row, { timeout: 5000 });
      if (by === "focus") await row.locator(".atom-main").focus({ timeout: 1000 });
      else await row.hover({ timeout: 1000 });
      await row.locator(".atom-edit").click({ timeout: 1000 });
      await form.waitFor({ timeout: 2000 });
      if (tries > 1) console.log(`       the pencil was there at attempt ${tries}`);
      return;
    } catch (error) {
      // The press may have come through although the click ran out of time.
      if (await form.isVisible()) return;
      if (error.name !== "TimeoutError" || Date.now() > end) throw error;
    }
  }
}

/** Entities of a kind and the number of steps, as the interface knows them. */
export function project(page, kind) {
  return page.evaluate(async kind => {
    const { useProject, allOf } = await import("/src/core/project.ts");
    const { entities, steps } = useProject.getState();
    return { list: allOf(entities, kind), steps: steps.length, last: steps.at(-1)?.text.en };
  }, kind);
}

/** Carries out a command and gives the ids of what it made. */
export function command(page, cmd, args) {
  return page.evaluate(async ({ cmd, args }) => (await (await import("/src/core/client.ts")).run(cmd, args)).created, {
    cmd,
    args,
  });
}

/** Waits until the search for the present entries has ended and its candidates are there. */
export function searched(page) {
  return until(page, async () => {
    const { useProject } = await import("/src/core/project.ts");
    const { useCandidates } = await import("/src/core/candidates.ts");
    const { live } = useProject.getState();
    return (
      live?.state.is === "done" && (live.state.structures === 0 || useCandidates.getState().problem === live.problem)
    );
  });
}

/** The example with formula, atoms and correlations as the app proposes them, in a new project. */
/** `unseen`: 13C signals to be taken for impurities as well, as happens to a weak carbon. */
export async function workedExample(page, unseen = []) {
  // Without the tour, which may be half done from an earlier time.
  if (!unseen.length) await page.locator(".start").waitFor();
  await page.evaluate(async () => {
    const { request } = await import("/src/core/client.ts");
    await request("project.new");
    await request("example.open");
  });
  await until(page, async () => {
    const { useProject } = await import("/src/core/project.ts");
    const kinds = [...useProject.getState().entities.values()].map(e => e.kind);
    return ["carbon", "cosy", "hmbc"].every(k => kinds.includes(k));
  });
  await command(page, "sample.set", { formula: "C14H18O2" });
  const spectra = Object.fromEntries((await project(page, "spectrum")).list.map(s => [s.kind, s.id]));
  await command(page, "peaks.pick", { spectrum: spectra.carbon, min_snr: 8 });
  const foreign = p => [29.71, ...unseen].some(x => Math.abs(p.at[0] - x) < 0.05);
  const grease = (await project(page, "peak")).list.filter(foreign).map(p => p.id);
  await command(page, "peaks.set_role", { peaks: grease, role: "impurity" });
  await command(page, "atoms.propose", {});
  for (const kind of ["cosy", "hmbc"])
    await command(page, "links.propose", { spectrum: spectra[kind], tolerance_indirect: 0, tolerance_proton: 0 });
  await searched(page);
  return spectra;
}

/** Where a value lies on the plot, in pixels of the page. */
export function pixelOf(page, id, x, y = null) {
  return page.evaluate(
    async ({ id, x, y }) => {
      const { useViews } = await import("/src/spectrum/views.ts");
      const { fetchSpectrum } = await import("/src/spectrum/data.ts");
      const { useProject } = await import("/src/core/project.ts");
      const { whole, toPixel } = await import("/src/spectrum/scale.ts");
      const spectrum = useProject.getState().entities.get(id);
      const data = await fetchSpectrum(spectrum);
      const box = document
        .querySelector(`.plot-frame[aria-label="${spectrum.label}"] .plot-area`)
        .getBoundingClientRect();
      const seen = useViews.getState().seen[id];
      const across = data.axes.at(-1);
      return [
        // the border of one pixel does not belong to the spectrum
        box.left + 1 + toPixel(seen?.x ?? whole(across), box.width - 2, x),
        y === null
          ? box.top + box.height / 2
          : box.top + 1 + toPixel(seen?.y ?? whole(data.axes[0]), box.height - 2, y),
      ];
    },
    { id, x, y },
  );
}

/** Shows a part of a spectrum. */
export function lookAt(page, id, x, y = null) {
  return page.evaluate(
    async ({ id, x, y }) => {
      const { look } = await import("/src/spectrum/views.ts");
      look(id, { x, y });
    },
    { id, x, y },
  );
}

export async function drag(page, from, to, { steps = 12, button = "left", hold = null } = {}) {
  if (hold) await page.keyboard.down(hold);
  await page.mouse.move(...from);
  await page.mouse.down({ button });
  await page.mouse.move(...to, { steps });
  await page.mouse.up({ button });
  if (hold) await page.keyboard.up(hold);
  await page.waitForTimeout(250);
}

export async function finish(browser) {
  await browser.close();
  console.log(failed ? `${failed} failed` : "all fine");
  process.exit(failed ? 1 : 0);
}
