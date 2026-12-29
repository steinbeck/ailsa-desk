/** Ailsa-Desk as a desktop app: one window, one core. */
import { appendFileSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import {
  app,
  BrowserWindow,
  dialog,
  type IpcMainEvent,
  type IpcMainInvokeEvent,
  ipcMain,
  Menu,
  nativeTheme,
  type OpenDialogOptions,
  screen,
  session,
  shell,
} from "electron";
import type { MenuModel } from "../../ui/src/core/transport.ts";
import { Arrivals, pathsIn } from "./arrivals.ts";
import { Core } from "./core.ts";
import { type Kept, placeOn, readKept, SMALLEST } from "./keepWindow.ts";
import { HOME, isPage, mayOpen } from "./links.ts";
import { firstMenu, template } from "./menu.ts";
import { announcePage, confine, keepQuiet, servePage } from "./page.ts";
import { pdfOf } from "./pdf.ts";
import { pickProperties } from "./pick.ts";
import { coreEnvironment, places, referenceFolder } from "./places.ts";
import { codeOf, reasonOf } from "./reason.ts";
import { titled } from "./title.ts";
import { afterStart, atStart, wayFor } from "./update/install.ts";
import { lineFor } from "./update/words.ts";
import { Updates } from "./update.ts";
import { type Language, word } from "./words.ts";
import { writeWhole } from "./writeWhole.ts";

const here = import.meta.dirname;
const where = places(app.isPackaged, process.resourcesPath, here, process.env);

app.setName("Ailsa-Desk");
/**
 * The start script of an AppImage adds this where the system forbids ordinary programs to make namespaces. Then the page has only
 * the filter for system calls around it. Read before the next line, which takes the switch away.
 */
const partly = app.commandLine.hasSwitch("no-sandbox");
app.enableSandbox();
// Chromium asks a server of Google for a dictionary as soon as a session exists, even if no window checks spelling and even if
// checking is switched off. Only without a language there is nothing to fetch.
app.on("session-created", session => session.setSpellCheckerLanguages([]));
announcePage();
// Chromium distrusts software drawing on Linux and would offer no WebGL2 at all on a computer without a usable graphics
// card. Mesa draws there correctly and twice as fast as the replacement Chromium brings along (measured in spikes/shells).
if (process.platform === "linux") app.commandLine.appendSwitch("ignore-gpu-blocklist");

if (!app.requestSingleInstanceLock()) app.exit(0);

const kept = { file: join(app.getPath("userData"), "window.json") };
const log = join(app.getPath("userData"), "logs", "desktop.log");
const arrivals = new Arrivals();

let window: BrowserWindow | null = null;
let core: Core | null = null;
/** Frames of the core that came before the page was there. */
let early: Uint8Array<ArrayBuffer>[] | null = [];
let language: Language = app.getPreferredSystemLanguages()[0]?.startsWith("de") ? "de" : "en";
let leaving = false;
/** What the start after an update has to know. */
const pending = join(app.getPath("userData"), "update.json");
let updates: Updates | null = null;

function note(text: string): void {
  try {
    appendFileSync(log, `${new Date().toISOString()} ${text.trimEnd()}\n`);
  } catch {
    // A full disk must not stop the app because of its log.
  }
}

function openLog(): void {
  mkdirSync(dirname(log), { recursive: true });
  if ((statSync(log, { throwIfNoEntry: false })?.size ?? 0) > 1 << 20) renameSync(log, `${log}.old`);
  note(
    `Ailsa-Desk ${app.getVersion()} starts, ${process.platform} ${process.arch}, Electron ${process.versions.electron}${partly ? ", sandbox without namespaces" : ""}, process ${process.pid}`,
  );
}

function startCore(): void {
  early = [];
  const mine = new Core(
    where.core,
    [
      "serve",
      "--data",
      join(app.getPath("userData"), "core"),
      "--resources",
      where.resources,
      ...referenceFolder(process.platform, process.env),
    ],
    coreEnvironment(app.isPackaged, process.env),
    {
      frame: frame => {
        if (core !== mine) return;
        if (early) early.push(frame);
        else window?.webContents.send("frame", frame);
      },
      said: text => note(`core: ${text}`),
      lost: reason => {
        note(`core lost: ${reason}`);
        if (core !== mine) return;
        core = null;
        window?.webContents.send("closed");
      },
    },
  );
  core = mine;
}

/** The page starts from nothing, and so does its core: each page gets one of its own. */
let pages = 0;
async function pageListens(): Promise<void> {
  pages += 1;
  note("the page is there");
  if (pages === 1 && (await afterStart(pending, app.getVersion()))) note("the version before this one is removed");
  if (pages > 1) {
    const old = core;
    core = null;
    await old?.end();
    startCore();
  }
  if (!core) window?.webContents.send("closed");
  const waiting = early ?? [];
  early = null;
  for (const frame of waiting) window?.webContents.send("frame", frame);
}

function showMenu(model: MenuModel): void {
  language = model.language;
  const act = (id: string) => window?.webContents.send("menu", id);
  Menu.setApplicationMenu(Menu.buildFromTemplate(template(model, process.platform, act)));
}

function background(): string {
  return nativeTheme.shouldUseDarkColors ? "#13232b" : "#eef3f4";
}

function openWindow(): void {
  let before: Kept | null = null;
  try {
    before = readKept(readFileSync(kept.file, "utf8"));
  } catch {
    // The first start.
  }
  const display = before ? screen.getDisplayMatching(before.bounds) : screen.getPrimaryDisplay();
  window = new BrowserWindow({
    ...placeOn(display.workArea, before),
    minWidth: Math.min(SMALLEST.width, display.workArea.width),
    minHeight: Math.min(SMALLEST.height, display.workArea.height),
    title: "Ailsa-Desk",
    backgroundColor: background(),
    ...(process.platform === "linux" ? { icon: join(here, "icon.png") } : {}),
    webPreferences: {
      preload: join(here, "preload.cjs"),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      webSecurity: true,
      devTools: !app.isPackaged,
      spellcheck: false,
    },
  });
  if (before?.maximized) window.maximize();
  // The page says what is open; its own title is only the name of the app.
  window.on("page-title-updated", event => event.preventDefault());
  const page = window.webContents;
  page.setWindowOpenHandler(() => ({ action: "deny" }));
  page.on("will-navigate", event => event.preventDefault());
  page.on("will-attach-webview", event => event.preventDefault());
  page.on("render-process-gone", (_event, details) => {
    note(`page gone: ${details.reason}`);
    arrivals.give(null);
    if (!leaving && details.reason !== "clean-exit") page.reload();
  });
  page.on("console-message", details => {
    if (details.level === "error") note(`page: ${details.message}`);
  });
  window.on("close", () => {
    if (!window) return;
    const now: Kept = { bounds: window.getNormalBounds(), maximized: window.isMaximized() };
    try {
      writeFileSync(kept.file, JSON.stringify(now));
    } catch (e) {
      note(`window place not kept: ${e}`);
    }
  });
  window.on("closed", () => {
    window = null;
    arrivals.give(null);
  });
  void window.loadURL(`${HOME}/index.html`);
}

/** Answers only the app's own page in its main frame. */
function own(event: IpcMainEvent | IpcMainInvokeEvent): boolean {
  const frame = event.senderFrame;
  return frame !== null && frame === window?.webContents.mainFrame && isPage(frame.url);
}

function on(channel: string, act: (...values: never[]) => void): void {
  ipcMain.on(channel, (event, ...values) => {
    if (own(event)) act(...(values as never[]));
  });
}

function answer(channel: string, act: (...values: never[]) => unknown): void {
  ipcMain.handle(channel, (event, ...values) => {
    if (!own(event)) throw new Error("not from the page");
    return act(...(values as never[]));
  });
}

async function pick(options: OpenDialogOptions): Promise<string[]> {
  if (!window) return [];
  const { canceled, filePaths } = await dialog.showOpenDialog(window, options);
  return canceled ? [] : filePaths;
}

async function askWhere(suggested: string, extensions: string[]): Promise<string | null> {
  if (!window) return null;
  const name = extensions[0] === "ailsadesk" ? word("projects", language) : (extensions[0]?.toUpperCase() ?? "");
  const { canceled, filePath } = await dialog.showSaveDialog(window, {
    title: word("save", language),
    defaultPath: join(app.getPath("documents"), basename(suggested)),
    filters: extensions.length ? [{ name, extensions }] : [],
    // The other systems ask of their own accord whether a file may be replaced.
    properties: ["showOverwriteConfirmation"],
  });
  if (canceled || !filePath) return null;
  remember(filePath);
  return filePath;
}

/** For "Open Recent" on the Mac and the list at the task bar of Windows. */
function remember(path: string | null): void {
  if (path?.toLowerCase().endsWith(".ailsadesk")) app.addRecentDocument(path);
}

/** Ends the core, exchanges the versions and starts the new one. If that fails, the old one goes on. */
async function renew(): Promise<void> {
  if (updates?.now().kind !== "ready") return;
  const last = core;
  core = null;
  await last?.end();
  const start = await updates.exchange(pending);
  if (!start) {
    note("update failed, the version before goes on");
    window?.webContents.reload();
    return;
  }
  note("the next version takes over");
  leaving = true;
  app.releaseSingleInstanceLock();
  start();
  app.exit(0);
}

function connect(): void {
  on("listening", () => void pageListens());
  on("frame", (frame: unknown) => {
    if (frame instanceof Uint8Array) core?.send(frame);
  });
  on("restart", () => window?.webContents.reload());
  on("ready-to-open", () =>
    arrivals.give(paths => {
      for (const path of paths) remember(path);
      window?.webContents.send("open", paths);
    }),
  );
  on("set-menu", (model: MenuModel) => showMenu(model));
  on("appearance", (mode: unknown) => {
    if (mode === "system" || mode === "light" || mode === "dark") nativeTheme.themeSource = mode;
  });
  on("document", (document: unknown) => {
    const { title, file, edited } = titled(document, process.platform);
    window?.setTitle(title);
    if (process.platform !== "darwin") return;
    window?.setRepresentedFilename(file);
    window?.setDocumentEdited(edited);
  });
  on("open-external", (url: unknown) => {
    if (typeof url === "string" && mayOpen(url)) void shell.openExternal(url);
    else note(`link refused: ${String(url).slice(0, 200)}`);
  });
  // Without a filter: spectra often have no ending at all, and the page explains files it cannot read.
  answer("pick-data", (what: unknown) =>
    pick({ title: word("spectra", language), properties: pickProperties(what, process.platform) }),
  );
  answer("pick-project", async () => {
    const filters = [{ name: word("projects", language), extensions: ["ailsadesk"] }];
    const path = (await pick({ properties: ["openFile"], filters }))[0] ?? null;
    remember(path);
    return path;
  });
  answer("save-as", (suggested: unknown, extensions: unknown) => {
    if (typeof suggested !== "string" || !Array.isArray(extensions)) return null;
    return askWhere(
      suggested,
      extensions.filter(e => typeof e === "string" && /^[a-z0-9]{1,12}$/i.test(e)) as string[],
    );
  });
  on("update-state", () => window?.webContents.send("update", updates?.now()));
  on("update-look", () => void updates?.look());
  on("update-load", () => void updates?.load());
  on("update-stop", () => updates?.stop());
  on("update-install", () => void renew());
  answer("save-pdf", async (html: unknown, suggested: unknown) => {
    if (typeof html !== "string" || typeof suggested !== "string") return null;
    const path = await askWhere(suggested, ["pdf"]);
    if (!path) return null;
    try {
      await writeWhole(path, await pdfOf(html));
      return path;
    } catch (e) {
      // An error would cross to the page as one English sentence. The log gets no path, it may name a compound.
      const failed = reasonOf(e);
      note(`PDF not written: ${failed.en} (${codeOf(e) ?? "no code"})`);
      return { failed };
    }
  });
  answer("info", () => ({
    system: `${{ darwin: "macOS", win32: "Windows", linux: "Linux" }[process.platform as string]} ${process.getSystemVersion()}, ${process.arch}`,
    shell: `Electron ${process.versions.electron}, Chromium ${process.versions.chrome}`,
    package: `${app.isPackaged ? (process.env["APPIMAGE"] ? "AppImage" : "installed") : "development"}${partly ? ", sandbox without namespaces" : ""}`,
  }));
}

// Whatever goes wrong unnoticed leaves at least a line.
process.on("unhandledRejection", reason => note(`unexpected: ${reason instanceof Error ? reason.stack : reason}`));

app.on("open-file", (event, path) => {
  event.preventDefault();
  arrivals.add([path]);
});
app.on("second-instance", (_event, words, folder) => {
  if (window?.isMinimized()) window.restore();
  window?.focus();
  arrivals.add(pathsIn(words, folder));
});
app.on("window-all-closed", () => app.quit());
app.on("before-quit", event => {
  leaving = true;
  if (!core) return;
  // The core still has to write the user's file. Everything else of the app is already gone from the screen.
  event.preventDefault();
  const last = core;
  core = null;
  window?.hide();
  void last.end().then(() => {
    note("ends");
    app.quit();
  });
});

app.on("session-created", keepQuiet);

void app.whenReady().then(async () => {
  openLog();
  const back = await atStart(pending, app.getVersion());
  if (back) {
    note("this version did not get going twice, the one before it returns");
    app.releaseSingleInstanceLock();
    back();
    app.exit(0);
    return;
  }
  // The core needs a moment; it uses the time the window needs.
  startCore();
  servePage(where.page, session.defaultSession);
  confine(session.defaultSession);
  updates = new Updates(
    app.getVersion(),
    app.isPackaged ? wayFor(process.platform, process.execPath, process.env) : { kind: "visit" },
    join(app.getPath("userData"), "updates"),
    state => {
      const line = lineFor(state);
      if (line) note(line);
      window?.webContents.send("update", state);
    },
  );
  void updates.tidy();
  connect();
  showMenu(firstMenu(language));
  // In the packaged app the words start with the program, in development also with the folder of the app.
  arrivals.add(pathsIn(app.isPackaged ? process.argv : process.argv.slice(1), process.cwd()));
  openWindow();
  let shown = background();
  nativeTheme.on("updated", () => {
    // On Linux a new colour is itself reported as an update; without the comparison the two chase each other for ever.
    if (background() === shown) return;
    shown = background();
    window?.setBackgroundColor(shown);
  });
});
