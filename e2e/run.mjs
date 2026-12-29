/**
 * Operates the installed app and looks at the result.
 *
 *   node e2e/run.mjs --app <program> --out <folder> [--only <part of a flow's name>] [--python <python>]
 *     [--packages <folder>] [--next <folder>]      for the flow of the update: the packages and the next version of them
 *     [--stand-ins <folder>]      with `fake-claude` of crates/desk-ai-check, which plays Claude Code in the flows with an AI
 *
 * Every file in e2e/flows is one flow: it exports `title` and a function that gets the tools below. A flow starts the app
 * itself, with a data folder of its own. The first step that fails ends its flow; the others still run. The exit code tells
 * whether all went well, `results.json` and the pictures tell the rest.
 */
import { execFile } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs, promisify } from "node:util";
import { sleep, startApp } from "./lib/app.mjs";

const { values: given } = parseArgs({
  options: Object.fromEntries(
    ["app", "out", "only", "python", "packages", "next", "stand-ins", "latest"].map(name => [name, { type: "string" }]),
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

/**
 * A `claude` that does what a script says, first on the search path of the app and of nothing else. Each flow gets a
 * fresh copy: macOS ends a program whose file was written over after it had run.
 */
function standInFor() {
  if (!given["stand-ins"]) return null;
  const exe = process.platform === "win32" ? ".exe" : "";
  const folder = mkdtempSync(join(tmpdir(), "stand-in-"));
  const claude = join(folder, `claude${exe}`);
  copyFileSync(join(resolve(given["stand-ins"]), `fake-claude${exe}`), claude);
  chmodSync(claude, 0o755);
  const script = join(folder, "script.json");
  const path = Object.keys(process.env).find(name => name.toUpperCase() === "PATH") ?? "PATH";
  return {
    env: { [path]: `${folder}${delimiter}${process.env[path] ?? ""}`, FAKE_CLAUDE: script },
    /** What it says and does from its next start on. */
    play: turns => writeFileSync(script, JSON.stringify(turns)),
  };
}

const results = [];
/** Written after every flow, also after one that was left out: the file is the evidence, and a gap in it has to be seen. */
const keep = result => {
  results.push(result);
  const all = { platform: `${process.platform}-${process.arch}`, results };
  writeFileSync(join(out, "results.json"), `${JSON.stringify(all, null, 1)}\n`);
};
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
  const standIn = standInFor();
  let pictures = 0;
  const tools = {
    desk,
    folder,
    python,
    program: given.app,
    standIn,
    packages: given.packages && resolve(given.packages),
    next: given.next && resolve(given.next),
    latest: given.latest,
    example: resolve(here, "..", "resources", "example", "example-1.zip"),
    async start(options = {}) {
      const app = await startApp({ program: given.app, env: standIn?.env, ...options });
      running.push(app);
      // As a person would have it. It does not cure the click that now and then never arrives on the Mac of the CI: seen three
      // times, in flows 06, 08 and 09, the last time with the window in front. The cause is not known.
      // Only there: on somebody's own Mac the system would first ask whether the shell may control other programs.
      if (process.platform === "darwin" && process.env.CI) await desk("front", app.child.pid);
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
    keep({ id, title: flow.title, ok: null, skipped: why, steps });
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
  // What a person agreed to is named by the flow.
  const hosts = running.flatMap(app => app.asked()).filter(host => !flow.agreed?.includes(host));
  const quiet = hosts.length === 0;
  const what = "nothing is asked of the network without consent";
  steps.push({ what, ok: quiet, ms: 0, ...(quiet ? {} : { note: hosts.join(", ") }) });
  console.log(quiet ? `  ok    ${what}` : `  FAIL  ${what}: ${hosts.join(", ")}`);
  ok &&= quiet;
  keep({ id, title: flow.title, ok, steps });
}
const bad = results.filter(r => r.ok === false);
const played = results.filter(r => !r.skipped);
const more = played.length < results.length ? `, ${results.length - played.length} left out` : "";
console.log(
  (bad.length ? `${bad.length} of ${played.length} flows failed` : `all ${played.length} flows passed`) + more,
);
// The debugging connection of a killed app may still be open.
process.exit(bad.length ? 1 : 0);
