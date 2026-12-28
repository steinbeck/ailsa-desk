import { app, BrowserWindow, dialog, ipcMain, Menu, net, protocol, safeStorage, session } from "electron";
import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, normalize, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { Core } from "./core.mjs";
import { update } from "./own-updater.mjs";

const here = import.meta.dirname, env = process.env;
const exe = process.platform === "win32" ? ".exe" : "";
// Installers restart the app without our environment, so an existing file in the home folder also switches the log on.
const fallbackLog = join(homedir(), "spike-shells.log"), logFile = env.SPIKE_LOG ?? (existsSync(fallbackLog) ? fallbackLog : null);
const log = (line) => { console.log(line); if (logFile) appendFileSync(logFile, `${Date.now()} ${line}\n`); };
let win = null, core = null;
const send = (m) => win?.webContents.send("shell-event", m);

const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
protocol.registerSchemesAsPrivileged([{ scheme: "app", privileges: { standard: true, secure: true, supportFetchAPI: true } }]);

async function builtinUpdate() {
  const { autoUpdater } = (await import("electron-updater")).default;
  autoUpdater.logger = { info: (m) => log(`UPDATER ${m}`), warn: (m) => log(`UPDATER ${m}`), error: (m) => log(`UPDATER error ${m}`), debug: () => {} };
  autoUpdater.on("error", (e) => say(`Update failed: ${e.message.split("\n")[0]}`));
  autoUpdater.on("update-downloaded", (i) => { say(`Installing ${i.version}`); setTimeout(() => autoUpdater.quitAndInstall(true, true), 500); });
  await autoUpdater.checkForUpdates();
}
const say = (text) => { log(`UPDATE ${text}`); send({ type: "update", text }); };
const relaunch = () => { app.relaunch(); app.quit(); };
async function checkForUpdates() {
  try {
    if (env.SPIKE_UPDATE === "own") await update({ base: env.SPIKE_UPDATE_URL ?? "http://127.0.0.1:8099/own", keyFile: join(here, "update-key.pem"), current: app.getVersion(), say, quit: () => app.quit(), relaunch });
    else await builtinUpdate();
  } catch (e) { say(`Update failed: ${e.message.split("\n")[0]}`); }
}

/**
 * Does a secret survive an update? macOS ties keychain entries to the signature of the app that made them. If the signature
 * changes with every build, the system asks for the login password after each update, and this call blocks until then.
 */
function keychainCheck() {
  const f = join(homedir(), "spike-keychain.bin");
  if (!existsSync(f)) { writeFileSync(f, safeStorage.encryptString("secret")); log(`KEYCHAIN written by ${app.getVersion()}`); return; }
  log(`KEYCHAIN asking as ${app.getVersion()}`); const t = Date.now();
  try { log(`KEYCHAIN ${safeStorage.decryptString(readFileSync(f)) === "secret" ? "read" : "wrong"} by ${app.getVersion()} after ${Date.now() - t} ms`); } catch (e) { log(`KEYCHAIN failed: ${e.message}`); }
}

function menu() {
  const act = (id, label, accelerator) => ({ id, label, accelerator, click: () => { log(`MENU ${id}`); id === "update" ? checkForUpdates() : send({ type: "menu", id }); } });
  Menu.setApplicationMenu(Menu.buildFromTemplate([
    ...(process.platform === "darwin" ? [{ role: "appMenu" }] : []),
    { label: "&File", submenu: [act("open", "Open Spectrum…", "CmdOrCtrl+O"), { type: "separator" }, process.platform === "darwin" ? { role: "close" } : { role: "quit" }] },
    { role: "editMenu" },
    { label: "&View", submenu: [act("zoomIn", "Zoom In", "CmdOrCtrl+Plus"), act("zoomOut", "Zoom Out", "CmdOrCtrl+-"), act("fit", "Fit Spectrum", "CmdOrCtrl+0")] },
    { label: "&Tools", submenu: [act("python", "Run Python", "CmdOrCtrl+Shift+Y"), act("lsd", "Run LSD", "CmdOrCtrl+Shift+L")] },
    { label: "&Help", role: "help", submenu: [act("update", "Check for Updates…")] },
  ]));
}

// Measured without a GPU, four CPU threads, 4096 x 2048 points: by default there is no WebGL2 at all. "enable-unsafe-swiftshader"
// alone creates a context that is lost at the first upload. "use-angle=swiftshader-webgl" draws in 67 ms, Mesa's llvmpipe in 33 ms.
// Chromium's blocklist is what keeps llvmpipe out.
if (process.platform === "linux" && !env.SPIKE_SWITCHES) app.commandLine.appendSwitch("ignore-gpu-blocklist");
if (env.SPIKE_SWITCHES) for (const s of env.SPIKE_SWITCHES.split(" ")) { const [k, v] = s.replace(/^--/, "").split("="); app.commandLine.appendSwitch(k, v); }
app.enableSandbox();
app.whenReady().then(() => {
  // Engines and the Python runtime travel inside the package.
  const bundle = join(app.isPackaged ? process.resourcesPath : here, "bundle"), inside = (...p) => { const f = join(bundle, ...p); return existsSync(f) ? f : undefined; };
  env.SPIKE_LSD ??= inside("engines", "bin", `lsd${exe}`) ?? "lsd";
  env.SPIKE_PYTHON ??= inside("python", ...(exe ? ["python.exe"] : ["bin", "python3.14"])) ?? "python3";
  core = new Core(env.SPIKE_CORE ?? join(app.isPackaged ? process.resourcesPath : join(here, "../core/target/release"), `spike-core${exe}`), (method, params) => { if (method === "lsd.progress") send({ type: "progress", ms: params.ms }); });
  const root = join(here, app.isPackaged ? "ui" : "../ui/dist");
  protocol.handle("app", async (req) => {
    const u = new URL(req.url), file = normalize(join(root, decodeURIComponent(u.pathname)));
    if (u.host !== "ui" || !file.startsWith(root + sep)) return new Response("not found", { status: 404 });
    const r = await net.fetch(pathToFileURL(file).toString());
    const h = new Headers(r.headers); h.set("Content-Security-Policy", CSP); h.set("X-Content-Type-Options", "nosniff");
    return new Response(r.body, { status: r.status, headers: h });
  });
  session.defaultSession.setPermissionRequestHandler((_w, _p, cb) => cb(false));
  const mine = (e) => { if (new URL(e.senderFrame.url).host !== "ui") throw new Error("unknown sender"); };
  ipcMain.handle("core", async (e, method, params) => { mine(e); return (await core.call(method, params)).result; });
  ipcMain.handle("open2d", async (e, path) => { mine(e); const { result, blob } = await core.call("bruker.open2d", { path }); return { meta: result, data: blob.buffer.slice(blob.byteOffset, blob.byteOffset + blob.length) }; });
  ipcMain.handle("pick", async (e) => { mine(e); const r = await dialog.showOpenDialog(win, { title: "Open spectrum", properties: ["openDirectory"] }); return r.canceled ? null : r.filePaths[0]; });
  ipcMain.handle("info", () => ({ version: app.getVersion(), startedAt: process.getCreationTime(), autoOpen: env.SPIKE_OPEN ?? null, bench: !!env.SPIKE_BENCH }));
  ipcMain.on("note", (_e, t) => log(String(t).slice(0, 4000)));
  ipcMain.on("ready", (_e, ms) => { log(`READY ${ms} version ${app.getVersion()}`); if (process.platform === "darwin" && existsSync(fallbackLog)) keychainCheck(); if (env.SPIKE_UPDATE_NOW) checkForUpdates(); });
  menu();
  win = new BrowserWindow({ width: 1280, height: 860, minWidth: 720, minHeight: 480, show: false, backgroundColor: "#14191b", webPreferences: { preload: join(here, "preload.cjs"), contextIsolation: true, sandbox: true, nodeIntegration: false, webSecurity: true, spellcheck: false } });
  win.once("ready-to-show", () => win.show());
  win.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
  win.webContents.on("will-navigate", (e) => e.preventDefault());
  win.webContents.on("render-process-gone", (_e, d) => log(`RENDERER GONE ${d.reason}`));
  win.loadURL("app://ui/index.html");
});
app.on("window-all-closed", () => app.quit());
app.on("quit", () => core?.end());
