// Throwaway: starts the app many times, clicks once, and looks closely when the click does not arrive.
//   node e2e/try-lost-click.mjs <program> <seconds> <out>
import { execFile } from "node:child_process";
import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { promisify } from "node:util";
import { sleep, startApp } from "./lib/app.mjs";

const [program, seconds, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const run = promisify(execFile);
const desk = (...words) => run("python", [join(import.meta.dirname, "lib", "desk.py"), ...words.map(String)]);
const WAYS = {
  "1 s": { switches: [], pause: 1000 },
  "2 s": { switches: [], pause: 2000 },
  "3 s": { switches: [], pause: 3000 },
  "picture, 2 s": { switches: [], pause: 2000, picture: true },
};
const within = (ms, promise) => Promise.race([promise.catch(e => `error: ${e.message}`), sleep(ms, "no answer")]);

const REAL = `
import sys, time, Quartz
x, y = float(sys.argv[1]), float(sys.argv[2])
for kind in ("kCGEventMouseMoved", "kCGEventLeftMouseDown", "kCGEventLeftMouseUp"):
    e = Quartz.CGEventCreateMouseEvent(None, getattr(Quartz, kind), (x, y), Quartz.kCGMouseButtonLeft)
    Quartz.CGEventPost(Quartz.kCGHIDEventTap, e); time.sleep(0.15)
`;

async function look(page, button) {
  const found = {};
  found.page = await within(
    3000,
    page.evaluate(() => ({ visible: document.visibilityState, focus: document.hasFocus(), seen: window.seen })),
  );
  found.frame = await within(2000, page.evaluate(() => new Promise(done => requestAnimationFrame(() => done("drawn")))));
  await within(20_000, desk("shot", join(out, `lost-${Date.now()}.png`)));
  found.again = await within(
    7000,
    button.click({ timeout: 5000 }).then(() => "arrived"),
  );
  found.seenAfterAgain = await within(3000, page.evaluate(() => window.seen));
  if (found.again !== "arrived") {
    const place = await within(
      3000,
      page.evaluate(() => {
        const b = [...document.querySelectorAll("button")].find(e => e.textContent === "Start without spectra");
        const r = b?.getBoundingClientRect();
        return r && [screenX + r.x + r.width / 2, screenY + outerHeight - innerHeight + r.y + r.height / 2];
      }),
    );
    if (Array.isArray(place)) await within(15_000, run("python", ["-c", REAL, ...place.map(String)]));
    await sleep(1000);
    found.real = await within(3000, page.locator(".frame").count());
    found.seenAfterReal = await within(3000, page.evaluate(() => window.seen));
  }
  return found;
}

const counts = Object.fromEntries(Object.keys(WAYS).map(k => [k, { starts: 0, lost: 0, failed: 0 }]));
const end = Date.now() + Number(seconds) * 1000;
for (let i = 0; Date.now() < end; i++) {
  const name = Object.keys(WAYS)[i % 4];
  const way = WAYS[name];
  let app;
  try {
    app = await startApp({ program, switches: way.switches });
    if (way.front) await desk("front", app.child.pid);
    await app.page.evaluate(() => {
      window.seen = [];
      for (const kind of ["pointermove", "pointerdown", "pointerup", "click"])
        addEventListener(kind, () => window.seen.push(kind), true);
    });
    const button = app.page.getByRole("button", { name: "Start without spectra" });
    if (way.picture) await app.page.screenshot({ scale: "device" });
    await sleep(way.pause);
    counts[name].starts++;
    const began = Date.now();
    const how = await button.click({ timeout: 8000 }).then(
      () => "arrived",
      e => e.message.trim().split("\n").at(-1).trim(),
    );
    if (how !== "arrived") {
      counts[name].lost++;
      const line = { name, i, readyMs: app.readyMs, waited: Date.now() - began, how, ...(await look(app.page, button)) };
      console.log(JSON.stringify(line));
      appendFileSync(join(out, "lost.jsonl"), `${JSON.stringify(line)}\n`);
    }
  } catch (e) {
    counts[name].failed++;
    console.log(name, "failed:", String(e.message).slice(0, 200));
  }
  app?.kill();
  await app?.over;
}
console.log(JSON.stringify(counts));
appendFileSync(join(out, "counts.json"), JSON.stringify(counts));
process.exit(0);
