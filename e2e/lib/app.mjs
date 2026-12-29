/** Starts the installed app like a user, with one addition: a port on this computer through which the page can be operated. */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync } from "node:fs";
import { createServer } from "node:net";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

export { sleep };

export async function until(what, probe, patience = 20_000) {
  let last = "";
  for (const end = Date.now() + patience; Date.now() < end; await sleep(40)) {
    try {
      const found = await probe();
      if (found) return found;
    } catch (e) {
      last = `: ${e instanceof Error ? e.message.split("\n")[0] : e}`;
    }
  }
  throw new Error(`waited in vain for ${what}${last}`);
}

/** Where the app keeps its data when nobody says otherwise, as after a start by the system. */
export function usualData() {
  if (process.platform === "darwin") return join(homedir(), "Library", "Application Support", "Ailsa-Desk");
  if (process.platform === "win32") return join(process.env.APPDATA, "Ailsa-Desk");
  return join(homedir(), ".config", "Ailsa-Desk");
}

/** Sends the core a request of its own, as the page does. The page ignores answers it did not ask for. */
export const ask = (page, method, params) =>
  page.evaluate(
    ([name, what]) => {
      const json = new TextEncoder().encode(JSON.stringify({ id: 900_000_000, method: name, params: what }));
      const frame = new Uint8Array(json.length + 1);
      frame.set(json, 1);
      window.ailsaDesk.send(frame);
    },
    [method, params],
  );

/** A folder for this start only, with a space and an umlaut in its name, because users have those too. */
export const newData = () => mkdtempSync(join(tmpdir(), "ailsa Prüfung "));

/** A port nobody uses, so that no forgotten app answers in place of the new one. */
const freePort = () =>
  new Promise((done, failed) => {
    const server = createServer().once("error", failed);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });

/** `files` are handed over on the command line, as the system does after a double click. */
export async function startApp({ program, data = newData(), files = [], switches = [], env = {} }) {
  const wanted = await freePort();
  // Chromium writes down what it asks of the network, on every system.
  const asked = join(mkdtempSync(join(tmpdir(), "ailsa network ")), "asked.json");
  const args = [
    `--remote-debugging-port=${wanted}`,
    `--user-data-dir=${data}`,
    `--log-net-log=${asked}`,
    ...switches,
    ...files,
  ];
  const began = Date.now();
  const child = spawn(program, args, { stdio: ["ignore", "ignore", "pipe"], env: { ...process.env, ...env } });
  let words = "";
  child.stderr.on("data", d => {
    words += d;
  });
  const over = new Promise(done => child.once("exit", (code, signal) => done(signal ?? code)));
  const alive = () => child.exitCode === null && child.signalCode === null;
  let browser;
  let page;
  const problems = [];
  try {
    const listed = async () =>
      (await (await fetch(`http://127.0.0.1:${wanted}/json/list`)).json()).some(t => t.url.startsWith("app://"));
    await until("the app", async () => !alive() || (await listed()), 60_000);
    if (!alive()) throw new Error(`the app ended at once: ${words.slice(-600)}`);
    // Attaching while the page is still being made can hang; then a second attempt succeeds.
    browser = await until(
      "the page to answer",
      () => chromium.connectOverCDP(`http://127.0.0.1:${wanted}`, { timeout: 8000 }),
      60_000,
    );
    page = await until("the page", () =>
      browser
        .contexts()[0]
        ?.pages()
        .find(p => p.url().startsWith("app://")),
    );
    page.on("pageerror", e => problems.push(String(e)));
    await page.locator(".start, .frame:not([aria-busy])").first().waitFor({ timeout: 60_000 });
  } catch (e) {
    child.kill("SIGKILL");
    throw e;
  }
  // Playwright pretends a light system unless told otherwise; here the real one counts.
  await page.emulateMedia({ colorScheme: null });
  const log = join(data, "logs", "desktop.log");
  return {
    page,
    child,
    data,
    problems,
    /** When the program was started, and how long it took until this connection stood; the page itself is ready earlier. */
    began,
    readyMs: Date.now() - began,
    log: () => (existsSync(log) ? readFileSync(log, "utf8") : ""),
    /** Closes the window and waits until everything has ended by itself. */
    async close(patience = 20_000) {
      await page.close().catch(() => {});
      const how = await Promise.race([over, sleep(patience, "too late")]);
      if (how === "too late") child.kill("SIGKILL");
      await browser.close().catch(() => {});
      return how;
    },
    /** Gives the project a name without the dialog of the system. The page ignores answers it did not ask for. */
    save: path =>
      page.evaluate(where => {
        const request = { id: 900_000_001, method: "project.save_as", params: { path: where } };
        const json = new TextEncoder().encode(JSON.stringify(request));
        const frame = new Uint8Array(json.length + 1);
        frame.set(json, 1);
        window.ailsaDesk.send(frame);
      }, path),
    kill: () => child.kill("SIGKILL"),
    over,
    /** Every host Chromium wanted something from so far. Core, Python and engines are not seen here, see linux/alone.sh. */
    asked: () => {
      if (!existsSync(asked)) throw new Error("Chromium kept no record of the network");
      const found = readFileSync(asked, "utf8").matchAll(/"url":"(?:https?|wss?):\/\/([^/"]+)/g);
      return [...new Set([...found].map(m => m[1]))].sort();
    },
  };
}

/** Ends the core of a running app as a crash would: at once, without asking. Returns the number of its process. */
export async function endCore(app) {
  const pid = app.corePid?.() ?? corePid(app.data);
  assert.ok(pid, "the process of the core is not to be found");
  process.kill(pid, "SIGKILL");
  return pid;
}

/** The core has the data folder of its app on its command line. */
function corePid(data) {
  const windows = process.platform === "win32";
  const list = windows
    ? JSON.parse(
        execFileSync("powershell", [
          "-NoProfile",
          "-Command",
          "ConvertTo-Json -InputObject @(Get-CimInstance Win32_Process -Filter \"Name='ailsa-desk-core.exe'\" | Select-Object ProcessId, CommandLine)",
        ]).toString() || "[]",
      ).map(p => [p.ProcessId, p.CommandLine])
    : execFileSync("ps", ["-A", "-ww", "-o", "pid=,command="])
        .toString()
        .split("\n")
        .map(line => /^\s*(\d+) (.*)$/.exec(line)?.slice(1) ?? [0, ""]);
  const [pid] = list.find(([, command]) => command?.includes("ailsa-desk-core") && command.includes(data)) ?? [];
  return Number(pid) || null;
}
