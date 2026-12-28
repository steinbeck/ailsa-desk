/** One small driver interface for every shell and system. */
import { execFile, spawn } from "node:child_process";
import { promisify } from "node:util";
import { existsSync, readFileSync, rmSync } from "node:fs";
import { basename } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const run = promisify(execFile);
const win = process.platform === "win32", mac = process.platform === "darwin";

async function until(what, f, ms = 45000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(25)) { try { const r = await f(); if (r) return r; } catch {} }
  throw new Error(`timed out: ${what}`);
}

/** Chromium and WebView2: the unmodified release package, remote debugging port, trusted input. */
async function cdp(port, ms) {
  const { chromium } = await import("playwright-core");
  await until("debugging port", async () => (await fetch(`http://127.0.0.1:${port}/json/version`)).ok, ms);
  const b = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
  const p = await until("page", () => b.contexts()[0].pages().find((q) => /ui|localhost/.test(q.url())));
  return {
    via: "Playwright over CDP", trusted: true, page: p,
    eval: (f, a) => p.evaluate(f, a),
    click: (s) => p.click(s),
    move: (x, y) => p.mouse.move(x, y),
    async drag(a, z, steps = 20) { await p.mouse.move(...a); await p.mouse.down(); await p.mouse.move(...z, { steps }); await p.mouse.up(); },
    async wheel(x, y, dy) { await p.mouse.move(x, y); await p.mouse.wheel(0, dy); },
    key: (k) => p.keyboard.press(k),
    shot: (file) => p.screenshot({ path: file, scale: "device" }),
    dropFolder: async (x, y, path) => {
      const s = await p.context().newCDPSession(p), data = { items: [], files: [path], dragOperationsMask: 1 };
      for (const type of ["dragEnter", "dragOver", "drop"]) await s.send("Input.dispatchDragEvent", { type, x, y, data });
    },
    dark: (on) => p.emulateMedia({ colorScheme: on ? "dark" : "light" }),
    close: () => b.close(),
  };
}

/** WebKit: W3C WebDriver, either WebKitWebDriver (Linux) or the server embedded into a test build (macOS). */
async function wd(port, capabilities, via, trusted) {
  const { remote } = await import("webdriverio");
  await until("WebDriver", async () => (await fetch(`http://127.0.0.1:${port}/status`)).ok);
  const b = await remote({ hostname: "127.0.0.1", port, logLevel: "error", capabilities: { ...capabilities, "wdio:enforceWebDriverClassic": true }, connectionRetryCount: 1, connectionRetryTimeout: 60000 });
  await b.setTimeout({ script: 60000 });
  const mouse = () => b.action("pointer", { parameters: { pointerType: "mouse" } });
  return {
    via, trusted, browser: b,
    eval: (f, a) => b.executeAsyncScript(`const done = arguments[arguments.length - 1]; Promise.resolve((${f})(arguments[0])).then((r) => done({ r: r === undefined ? null : r }), (e) => done({ e: String(e) }));`, [a ?? null]).then((o) => { if (o?.e) throw new Error(o.e); return o?.r; }),
    click: (s) => b.$(s).click(),
    move: (x, y) => mouse().move({ x: Math.round(x), y: Math.round(y) }).perform(),
    async drag(a, z, steps = 20) { let m = mouse().move({ x: Math.round(a[0]), y: Math.round(a[1]) }).down(); for (let i = 1; i <= steps; i++) m = m.move({ duration: 10, x: Math.round(a[0] + ((z[0] - a[0]) * i) / steps), y: Math.round(a[1] + ((z[1] - a[1]) * i) / steps) }); await m.up().perform(); },
    wheel: (x, y, dy) => b.action("wheel").scroll({ x: Math.round(x), y: Math.round(y), deltaX: 0, deltaY: dy, duration: 0 }).perform(),
    key: (k) => b.keys(k.split("+")),
    shot: (file) => b.saveScreenshot(file),
    close: () => b.deleteSession(),
  };
}

/** Start the app at `exe` and attach. Returns the driver, the start time and the way to end it. */
export async function start({ shell, exe, env, log, args = [], attach = true }) {
  if (existsSync(log)) rmSync(log);
  const e = { ...process.env, ...env, SPIKE_LOG: log };
  const io = { stdio: ["ignore", "inherit", "inherit"] };
  let child, t0 = Date.now(), d = null, helper = null;
  if (!attach) child = spawn(exe, args, { env: e, ...io });
  else if (shell === "electron") { child = spawn(exe, ["--remote-debugging-port=9222", ...args], { env: e, ...io }); d = await cdp(9222); }
  else if (win) {
    // Two ways to open the debugging port of an unmodified package. The environment variable is the documented one.
    for (const way of ["environment variable", "machine policy"]) {
      if (way === "machine policy") await run("reg", ["add", "HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments", "/v", basename(exe), "/t", "REG_SZ", "/d", "--remote-debugging-port=9222", "/f"]);
      t0 = Date.now(); child = spawn(exe, args, { env: way === "machine policy" ? e : { ...e, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222" }, ...io });
      try { d = await cdp(9222, 15000); d.via += `, port opened by ${way}`; break; } catch (x) {
        console.log(`WebView2: ${way} did not open the port`);
        const q = await run("powershell", ["-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"name='msedgewebview2.exe'\" | Select-Object -First 1 -ExpandProperty CommandLine; whoami /groups | Select-String 'Mandatory Label'"]).catch((y) => y); console.log(q.stdout);
        child.kill(); await sleep(1500); if (way === "machine policy") throw x;
      }
    }
  }
  else if (mac) { child = spawn(exe, args, { env: { ...e, TAURI_WEBDRIVER_PORT: "4445" }, ...io }); d = await wd(4445, {}, "WebDriver server embedded into a test build", false); }
  else {
    helper = spawn("WebKitWebDriver", ["--port=4444"], { env: { ...e, TAURI_AUTOMATION: "true", TAURI_WEBVIEW_AUTOMATION: "true" }, ...io });
    await until("WebKitWebDriver", async () => (await fetch("http://127.0.0.1:4444/status")).ok); t0 = Date.now();
    d = await wd(4444, { browserName: "wry", "webkitgtk:browserOptions": { binary: exe, args } }, "WebKitWebDriver", true);
  }
  const line = await until("READY in the log", () => existsSync(log) && readFileSync(log, "utf8").split("\n").find((l) => l.includes("READY")));
  return {
    d, child, readyMs: Number(line.split(" ")[0]) - t0, version: line.split(" version ")[1]?.trim(),
    logText: () => readFileSync(log, "utf8"),
    async stop() { await d?.close().catch(() => {}); child?.kill(); helper?.kill(); if (helper) await run("pkill", ["-x", basename(exe).slice(0, 15)]).catch(() => {}); await sleep(800); if (child && child.exitCode === null) child.kill("SIGKILL"); },
  };
}
export { sleep, until, win, mac };
