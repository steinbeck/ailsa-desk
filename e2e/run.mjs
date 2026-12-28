/**
 * Operates the installed app and looks at the result.
 *
 *   node e2e/run.mjs --app <program> --out <folder> [--only <part of a flow's name>] [--python <python>]
 *     [--packages <folder>] [--next <folder>]      for the flow of the update: the packages and the next version of them
 *
 * Every file in e2e/flows is one flow: it exports `title` and a function that gets the tools below. A flow starts the app
 * itself, with a data folder of its own. The first step that fails ends its flow; the others still run. The exit code tells
 * whether all went well, `results.json` and the pictures tell the rest.
 */
import { execFile } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs, promisify } from "node:util";
import { sleep, startApp } from "./lib/app.mjs";

const { values: given } = parseArgs({
  options: Object.fromEntries(
    ["app", "out", "only", "python", "packages", "next"].map(name => [name, { type: "string" }]),
  ),
});
if (!given.app || !given.out) throw new Error("--app and --out are needed");
const here = import.meta.dirname;
const out = resolve(given.out);
mkdirSync(out, { recursive: true });
const python = given.python ?? (process.platform === "win32" ? "python" : "python3");
const run = promisify(execFile);

/** Real mouse, keyboard and screen, see lib/desk.py. */
const desk = async (...words) => {
  const { stdout } = await run(python, [join(here, "lib", "desk.py"), ...words.map(String)], { timeout: 90_000 });
  return stdout.trim();
};

const results = [];
const names = readdirSync(join(here, "flows")).filter(
  f => f.endsWith(".mjs") && (!given.only || f.includes(given.only)),
);
if (names.length === 0) throw new Error("no such flow");
for (const name of names.sort()) {
  const flow = await import(pathToFileURL(join(here, "flows", name)).href);
  const id = name.replace(/\.mjs$/, "");
  const folder = join(out, id);
  mkdirSync(folder, { recursive: true });
  const steps = [];
  const running = [];
  let pictures = 0;
  const tools = {
    desk,
    folder,
    python,
    program: given.app,
    packages: given.packages && resolve(given.packages),
    next: given.next && resolve(given.next),
    example: resolve(here, "..", "resources", "example", "example-1.zip"),
    async start(options = {}) {
      const app = await startApp({ program: given.app, ...options });
      running.push(app);
      return app;
    },
    async shot(page, what) {
      const file = join(folder, `${String(++pictures).padStart(2, "0")}-${what}.png`);
      await page.screenshot({ path: file, scale: "device" });
      return file;
    },
    /** Ends an app that was started by the system: its log says which process it is. */
    async stopByLog(log) {
      const all = existsSync(log) ? [...readFileSync(log, "utf8").matchAll(/ starts, .* process (\d+)$/gm)] : [];
      const pid = Number(all.at(-1)?.[1]);
      const alive = () => {
        try {
          return process.kill(pid, 0);
        } catch {
          return false;
        }
      };
      if (!pid || !alive()) return;
      process.kill(pid);
      for (let i = 0; i < 150 && alive(); i++) await sleep(100);
    },
    /** The whole screen, for what is not part of the page. */
    screen: what => desk("shot", join(folder, `${String(++pictures).padStart(2, "0")}-${what}.png`)),
    async step(what, act) {
      const began = Date.now();
      try {
        const note = await act();
        steps.push({ what, ok: true, ms: Date.now() - began, ...(note === undefined ? {} : { note }) });
        console.log(
          `  ok    ${what}${note === undefined ? "" : `: ${typeof note === "string" ? note : JSON.stringify(note)}`}`,
        );
      } catch (e) {
        const why = String(e?.stderr || e?.message || e).trim();
        steps.push({ what, ok: false, ms: Date.now() - began, note: why });
        console.log(`  FAIL  ${what}: ${why}`);
        await desk("shot", join(folder, "99-screen-after-failure.png")).catch(() => {});
        for (const app of running)
          await app.page.screenshot({ path: join(folder, "99-page-after-failure.png") }).catch(() => {});
        throw new Error("step failed", { cause: e });
      }
    },
  };
  const why = flow.skip?.(tools);
  if (why) {
    console.log(`${id}: left out, ${why}`);
    results.push({ id, title: flow.title, ok: true, skipped: why, steps });
    continue;
  }
  console.log(`${id}: ${flow.title}`);
  let ok = true;
  try {
    await flow.default(tools);
  } catch (e) {
    ok = false;
    if (e?.message !== "step failed") {
      steps.push({ what: "flow", ok: false, ms: 0, note: String(e?.stack ?? e) });
      console.log(`  FAIL  ${e?.stack ?? e}`);
    }
  }
  for (const app of running) {
    writeFileSync(join(folder, "desktop.log"), app.log());
    app.kill();
  }
  results.push({ id, title: flow.title, ok, steps });
  writeFileSync(
    join(out, "results.json"),
    `${JSON.stringify({ platform: `${process.platform}-${process.arch}`, results }, null, 1)}\n`,
  );
}
const bad = results.filter(r => !r.ok);
console.log(bad.length ? `${bad.length} of ${results.length} flows failed` : `all ${results.length} flows passed`);
// The debugging connection of a killed app may still be open.
process.exit(bad.length ? 1 : 0);
