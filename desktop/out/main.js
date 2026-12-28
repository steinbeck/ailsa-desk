// src/main.ts
import { appendFileSync, mkdirSync, readFileSync, renameSync, statSync as statSync2, writeFileSync } from "node:fs";
import { basename, dirname, join as join3 } from "node:path";
import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  Menu,
  nativeTheme,
  screen,
  session,
  shell
} from "electron";

// src/arrivals.ts
import { statSync } from "node:fs";
import { resolve } from "node:path";
function pathsIn(words, folder) {
  return words.slice(1).filter((w) => w !== "" && w !== "." && !w.startsWith("-")).map((w) => resolve(folder, w)).filter((path) => statSync(path, { throwIfNoEntry: false }) !== void 0);
}
var Arrivals = class {
  waiting = [];
  taker = null;
  timer;
  add(paths) {
    if (paths.length === 0) return;
    this.waiting.push(...paths);
    this.plan();
  }
  /** From now on they go here; `null` while the page is away. */
  give(taker) {
    this.taker = taker;
    this.plan();
  }
  plan() {
    clearTimeout(this.timer);
    if (!this.taker || this.waiting.length === 0) return;
    this.timer = setTimeout(() => {
      const paths = this.waiting;
      this.waiting = [];
      this.taker?.(paths);
    }, 80);
  }
};

// src/core.ts
import { spawn } from "node:child_process";

// src/frames.ts
var MOST = 1 << 30;
var FrameReader = class {
  found;
  head = Buffer.alloc(4);
  got = 0;
  body = null;
  filled = 0;
  constructor(found) {
    this.found = found;
  }
  /** Takes the next piece of the stream, wherever it was cut. */
  take(chunk) {
    let at = 0;
    while (at < chunk.length) {
      if (!this.body) {
        const n2 = Math.min(4 - this.got, chunk.length - at);
        chunk.copy(this.head, this.got, at, at + n2);
        this.got += n2;
        at += n2;
        if (this.got < 4) return;
        const length = this.head.readUInt32LE(0);
        if (length === 0 || length > MOST) throw new Error(`unreasonable frame length ${length}`);
        this.body = new Uint8Array(length);
        this.filled = 0;
      }
      const n = Math.min(this.body.length - this.filled, chunk.length - at);
      this.body.set(chunk.subarray(at, at + n), this.filled);
      this.filled += n;
      at += n;
      if (this.filled === this.body.length) {
        const frame = this.body;
        this.body = null;
        this.got = 0;
        this.found(frame);
      }
    }
  }
};
function lengthOf(frame) {
  const head = Buffer.alloc(4);
  head.writeUInt32LE(frame.length);
  return head;
}

// src/core.ts
var Core = class {
  process;
  over;
  leaving = false;
  gone = false;
  constructor(program, args, env, listener) {
    this.process = spawn(program, args, { env, stdio: "pipe", windowsHide: true });
    const reader = new FrameReader((frame) => listener.frame(frame));
    this.over = new Promise((done) => {
      const end = (reason) => {
        if (this.gone) return;
        this.gone = true;
        done();
        if (!this.leaving) listener.lost(reason);
      };
      this.process.on("error", (e) => end(e.message));
      this.process.on("exit", (code, signal) => end(signal ? `ended by ${signal}` : `ended with code ${code}`));
    });
    this.process.stdout.on("data", (chunk) => {
      try {
        reader.take(chunk);
      } catch (e) {
        listener.said(`${e}
`);
        this.process.kill();
      }
    });
    this.process.stderr.setEncoding("utf8").on("data", (text) => listener.said(text));
    this.process.stdin.on("error", () => {
    });
  }
  send(frame) {
    if (this.gone || this.leaving) return;
    this.process.stdin.write(lengthOf(frame));
    this.process.stdin.write(frame);
  }
  /**
   * Closes the way in and waits: the core then writes the user's file and notes that it ended well. Only one that does not
   * finish in time is stopped by force.
   */
  async end(patience = 1e4) {
    if (!this.leaving) {
      this.leaving = true;
      this.process.stdin.end();
    }
    let timer;
    const late = new Promise((done) => {
      timer = setTimeout(done, patience, "late");
    });
    if (await Promise.race([this.over, late]) === "late") {
      this.process.kill("SIGKILL");
      await this.over;
    }
    clearTimeout(timer);
  }
};

// src/keepWindow.ts
var USUAL = { width: 1360, height: 880 };
var SMALLEST = { width: 900, height: 600 };
function readKept(text) {
  try {
    const { bounds, maximized } = JSON.parse(text);
    const numbers = [bounds.x, bounds.y, bounds.width, bounds.height];
    return numbers.every(Number.isFinite) ? { bounds, maximized: maximized === true } : null;
  } catch {
    return null;
  }
}
function placeOn(area, kept2) {
  const width = Math.min(kept2?.bounds.width ?? USUAL.width, area.width);
  const height = Math.min(kept2?.bounds.height ?? USUAL.height, area.height);
  const middle = {
    x: Math.round(area.x + (area.width - width) / 2),
    y: Math.round(area.y + (area.height - height) / 2),
    width,
    height
  };
  if (!kept2) return middle;
  const { x, y } = kept2.bounds;
  const reachable = x + width > area.x + 80 && x < area.x + area.width - 80 && y >= area.y && y < area.y + area.height - 40;
  if (!reachable) return middle;
  return {
    x: Math.max(area.x, Math.min(x, area.x + area.width - width)),
    y: Math.max(area.y, Math.min(y, area.y + area.height - height)),
    width,
    height
  };
}

// src/links.ts
var SCHEME = "app";
var HOME = `${SCHEME}://ailsa-desk`;
function isPage(address) {
  const url = URL.parse(address);
  return url !== null && url.protocol === `${SCHEME}:` && url.host === "ailsa-desk";
}
var PLACES = [
  { host: "github.com", path: "/steinbeck/ailsa-desk" },
  { host: "steinbeck.github.io", path: "/ailsa-desk" },
  { host: "doi.org" },
  { host: "nmrxiv.org" },
  { host: "nuzillard.github.io" },
  { host: "code.claude.com" },
  { host: "platform.claude.com" },
  { host: "creativecommons.org" }
];
function mayOpen(address) {
  const url = URL.parse(address);
  if (url?.protocol !== "https:" || url.username || url.password || url.port) return false;
  return PLACES.some(
    (p) => url.hostname === p.host && (!p.path || url.pathname === p.path || url.pathname.startsWith(`${p.path}/`))
  );
}

// src/words.ts
var WORDS = {
  about: { en: "About Ailsa-Desk", de: "\xDCber Ailsa-Desk" },
  services: { en: "Services", de: "Dienste" },
  hide: { en: "Hide Ailsa-Desk", de: "Ailsa-Desk ausblenden" },
  hideOthers: { en: "Hide Others", de: "Andere ausblenden" },
  unhide: { en: "Show All", de: "Alle einblenden" },
  quit: { en: "Quit Ailsa-Desk", de: "Ailsa-Desk beenden" },
  exit: { en: "Exit", de: "Beenden" },
  cut: { en: "Cut", de: "Ausschneiden" },
  copy: { en: "Copy", de: "Kopieren" },
  paste: { en: "Paste", de: "Einf\xFCgen" },
  selectAll: { en: "Select All", de: "Alles ausw\xE4hlen" },
  zoomIn: { en: "Larger Text", de: "Gr\xF6\xDFere Schrift" },
  zoomOut: { en: "Smaller Text", de: "Kleinere Schrift" },
  resetZoom: { en: "Usual Text Size", de: "\xDCbliche Schriftgr\xF6\xDFe" },
  fullscreen: { en: "Full Screen", de: "Vollbild" },
  window: { en: "Window", de: "Fenster" },
  minimize: { en: "Minimize", de: "Im Dock ablegen" },
  zoomWindow: { en: "Zoom", de: "Zoomen" },
  front: { en: "Bring All to Front", de: "Alle nach vorne bringen" },
  close: { en: "Close Window", de: "Fenster schlie\xDFen" },
  spectra: { en: "Spectra and data", de: "Spektren und Daten" },
  projects: { en: "Ailsa-Desk project", de: "Ailsa-Desk-Projekt" },
  allFiles: { en: "All files", de: "Alle Dateien" }
};
function word(name, language2) {
  return WORDS[name][language2];
}

// src/menu.ts
var LINE = { type: "separator" };
function template(model, platform, act) {
  const { language: language2 } = model;
  const mac = platform === "darwin";
  const role = (name, text, accelerator) => ({
    role: name,
    label: word(text, language2),
    ...accelerator ? { accelerator } : {}
  });
  const own2 = (item) => ({
    id: item.id,
    label: item.label.replaceAll("&", "&&"),
    enabled: item.enabled,
    ...item.checked === void 0 ? {} : { type: "checkbox", checked: item.checked },
    ...item.accelerator ? { accelerator: item.accelerator } : {},
    click: () => act(item.id)
  });
  const items = (id) => model.menus.find((m) => m.id === id)?.items ?? [];
  const everything = model.menus.flatMap((m) => m.items);
  const inAppMenu = mac ? ["about", "settings"] : [];
  const settings = everything.find((i) => i.id === "settings");
  const about = everything.find((i) => i.id === "about");
  const menus = model.menus.map((menu) => {
    const list = items(menu.id).filter((i) => !inAppMenu.includes(i.id)).map(own2);
    if (menu.id === "file") {
      if (mac) list.push(LINE, role("close", "close"));
      else list.push(LINE, role("quit", "exit", platform === "linux" ? "Ctrl+Q" : void 0));
    }
    if (menu.id === "edit") {
      const after = Math.max(-1, ...list.map((e, i) => e.id === "undo" || e.id === "redo" ? i : -1)) + 1;
      const clipboard = [
        role("cut", "cut"),
        role("copy", "copy"),
        role("paste", "paste"),
        role("selectAll", "selectAll")
      ];
      list.splice(after, 0, ...after > 0 ? [LINE] : [], ...clipboard, ...after < list.length ? [LINE] : []);
    }
    if (menu.id === "view") {
      list.push(LINE, role("zoomIn", "zoomIn"), role("zoomOut", "zoomOut"), role("resetZoom", "resetZoom"));
      list.push(LINE, role("togglefullscreen", "fullscreen"));
    }
    return {
      id: menu.id,
      label: menu.label.replaceAll("&", "&&"),
      submenu: list,
      ...menu.id === "help" ? { role: "help" } : {}
    };
  });
  if (!mac) return withLetters(menus);
  const app2 = {
    label: "Ailsa-Desk",
    submenu: [
      about ? { ...own2(about), label: word("about", language2) } : role("about", "about"),
      LINE,
      ...settings ? [own2(settings), LINE] : [],
      role("services", "services"),
      LINE,
      role("hide", "hide"),
      role("hideOthers", "hideOthers"),
      role("unhide", "unhide"),
      LINE,
      role("quit", "quit")
    ]
  };
  const window2 = {
    label: word("window", language2),
    role: "windowMenu",
    submenu: [role("minimize", "minimize"), role("zoom", "zoomWindow"), LINE, role("front", "front")]
  };
  const help = menus.findIndex((m) => m.id === "help");
  menus.splice(help < 0 ? menus.length : help, 0, window2);
  return [app2, ...menus];
}
function withLetters(entries) {
  const taken = /* @__PURE__ */ new Set();
  return entries.map((entry) => {
    const inner = Array.isArray(entry.submenu) ? { submenu: withLetters(entry.submenu) } : {};
    if (!entry.label) return { ...entry, ...inner };
    const label = entry.label;
    const starts = [...label.matchAll(/(?<=^|[\s-])[\p{L}\d]/gu)].map((m) => m.index);
    const others = [...label.matchAll(/[\p{L}\d]/gu)].map((m) => m.index);
    const at = [...starts, ...others].find((i) => !taken.has(label[i].toLowerCase()));
    if (at === void 0) return { ...entry, ...inner };
    taken.add(label[at].toLowerCase());
    return { ...entry, ...inner, label: `${label.slice(0, at)}&${label.slice(at)}` };
  });
}
function firstMenu(language2) {
  const names = language2 === "de" ? ["Ablage", "Bearbeiten"] : ["File", "Edit"];
  return {
    language: language2,
    menus: [
      { id: "file", label: names[0], items: [] },
      { id: "edit", label: names[1], items: [] }
    ]
  };
}

// src/page.ts
import { readFile } from "node:fs/promises";
import { extname, join, normalize, sep } from "node:path";
import { protocol } from "electron";
var POLICY = [
  "default-src 'none'",
  "script-src 'self'",
  // React Aria adds one small style element of its own, named here by its content. If an update changes it, the log of the
  // app says so and the end-to-end test fails.
  "style-src 'self' 'sha256-38RhXrc7EdReTKsOm23ZPOCUgniTUUcjky8QOOrQx6o='",
  "img-src 'self' data: blob:",
  "font-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
  "object-src 'none'"
].join("; ");
var TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".wasm": "application/wasm",
  ".txt": "text/plain; charset=utf-8"
};
function announcePage() {
  protocol.registerSchemesAsPrivileged([
    { scheme: SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } }
  ]);
}
function servePage(folder, session2) {
  session2.protocol.handle(SCHEME, async (request) => {
    const url = new URL(request.url);
    const file = normalize(join(folder, decodeURIComponent(url.pathname)));
    if (request.method !== "GET" || !isPage(request.url) || !file.startsWith(folder + sep)) {
      return new Response(null, { status: 404 });
    }
    const type = TYPES[extname(file)];
    const found = type ? await readFile(file).catch(() => null) : null;
    if (!type || !found) return new Response(null, { status: 404 });
    return new Response(new Uint8Array(found), {
      headers: {
        "Content-Type": type,
        "Content-Security-Policy": POLICY,
        "X-Content-Type-Options": "nosniff",
        "Cross-Origin-Opener-Policy": "same-origin"
      }
    });
  });
}
function confine(session2) {
  session2.setPermissionRequestHandler((_page, right, answer2) => answer2(right === "clipboard-sanitized-write"));
  session2.setPermissionCheckHandler((_page, right) => right === "clipboard-sanitized-write");
  session2.setDevicePermissionHandler(() => false);
  session2.on("will-download", (event) => event.preventDefault());
  session2.webRequest.onBeforeRequest((request, answer2) => {
    const own2 = ["app:", "blob:", "data:", "devtools:"].some((s) => request.url.startsWith(s));
    answer2({ cancel: !own2 });
  });
}

// src/places.ts
import { existsSync } from "node:fs";
import { join as join2 } from "node:path";
function places(packaged, resourcesPath, here2, env) {
  const exe = process.platform === "win32" ? ".exe" : "";
  if (packaged) {
    return {
      page: join2(here2, "page"),
      core: join2(resourcesPath, "bin", `ailsa-desk-core${exe}`),
      resources: resourcesPath
    };
  }
  const root = join2(here2, "..", "..");
  const built = ["release", "debug"].map((p) => join2(root, "target", p, `ailsa-desk-core${exe}`));
  return {
    page: join2(root, "ui", "dist"),
    core: env["AILSA_DESK_CORE"] ?? built.find(existsSync) ?? built[1],
    resources: env["AILSA_DESK_RESOURCES"] ?? join2(root, "resources")
  };
}
function coreEnvironment(packaged, env) {
  if (!packaged) return env;
  return Object.fromEntries(Object.entries(env).filter(([name]) => !name.startsWith("AILSA_DESK_")));
}

// src/main.ts
var here = import.meta.dirname;
var where = places(app.isPackaged, process.resourcesPath, here, process.env);
app.setName("Ailsa-Desk");
app.enableSandbox();
announcePage();
if (process.platform === "linux") app.commandLine.appendSwitch("ignore-gpu-blocklist");
if (!app.requestSingleInstanceLock()) app.exit(0);
var kept = { file: join3(app.getPath("userData"), "window.json") };
var log = join3(app.getPath("userData"), "logs", "desktop.log");
var arrivals = new Arrivals();
var window = null;
var core = null;
var early = [];
var language = app.getPreferredSystemLanguages()[0]?.startsWith("de") ? "de" : "en";
var leaving = false;
function note(text) {
  try {
    appendFileSync(log, `${(/* @__PURE__ */ new Date()).toISOString()} ${text.trimEnd()}
`);
  } catch {
  }
}
function openLog() {
  mkdirSync(dirname(log), { recursive: true });
  if ((statSync2(log, { throwIfNoEntry: false })?.size ?? 0) > 1 << 20) renameSync(log, `${log}.old`);
  note(
    `Ailsa-Desk ${app.getVersion()} starts, ${process.platform} ${process.arch}, Electron ${process.versions.electron}`
  );
}
function startCore() {
  early = [];
  const mine = new Core(
    where.core,
    ["serve", "--data", join3(app.getPath("userData"), "core"), "--resources", where.resources],
    coreEnvironment(app.isPackaged, process.env),
    {
      frame: (frame) => {
        if (core !== mine) return;
        if (early) early.push(frame);
        else window?.webContents.send("frame", frame);
      },
      said: (text) => note(`core: ${text}`),
      lost: (reason) => {
        note(`core lost: ${reason}`);
        if (core !== mine) return;
        core = null;
        window?.webContents.send("closed");
      }
    }
  );
  core = mine;
}
var pages = 0;
async function pageListens() {
  pages += 1;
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
function showMenu(model) {
  language = model.language;
  const act = (id) => window?.webContents.send("menu", id);
  Menu.setApplicationMenu(Menu.buildFromTemplate(template(model, process.platform, act)));
}
function background() {
  return nativeTheme.shouldUseDarkColors ? "#13232b" : "#eef3f4";
}
function openWindow() {
  let before = null;
  try {
    before = readKept(readFileSync(kept.file, "utf8"));
  } catch {
  }
  const display = before ? screen.getDisplayMatching(before.bounds) : screen.getPrimaryDisplay();
  window = new BrowserWindow({
    ...placeOn(display.workArea, before),
    minWidth: Math.min(SMALLEST.width, display.workArea.width),
    minHeight: Math.min(SMALLEST.height, display.workArea.height),
    title: "Ailsa-Desk",
    backgroundColor: background(),
    ...process.platform === "linux" ? { icon: join3(here, "icon.png") } : {},
    webPreferences: {
      preload: join3(here, "preload.cjs"),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      webSecurity: true,
      devTools: !app.isPackaged,
      spellcheck: false
    }
  });
  if (before?.maximized) window.maximize();
  const page = window.webContents;
  page.setWindowOpenHandler(() => ({ action: "deny" }));
  page.on("will-navigate", (event) => event.preventDefault());
  page.on("will-attach-webview", (event) => event.preventDefault());
  page.on("render-process-gone", (_event, details) => {
    note(`page gone: ${details.reason}`);
    arrivals.give(null);
    if (!leaving && details.reason !== "clean-exit") page.reload();
  });
  page.on("console-message", (details) => {
    if (details.level === "error") note(`page: ${details.message}`);
  });
  window.on("close", () => {
    if (!window) return;
    const now = { bounds: window.getNormalBounds(), maximized: window.isMaximized() };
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
function own(event) {
  const frame = event.senderFrame;
  return frame !== null && frame === window?.webContents.mainFrame && isPage(frame.url);
}
function on(channel, act) {
  ipcMain.on(channel, (event, ...values) => {
    if (own(event)) act(...values);
  });
}
function answer(channel, act) {
  ipcMain.handle(channel, (event, ...values) => {
    if (!own(event)) throw new Error("not from the page");
    return act(...values);
  });
}
async function pick(options) {
  if (!window) return [];
  const { canceled, filePaths } = await dialog.showOpenDialog(window, options);
  return canceled ? [] : filePaths;
}
function connect() {
  on("listening", () => void pageListens());
  on("frame", (frame) => {
    if (frame instanceof Uint8Array) core?.send(frame);
  });
  on("again", () => window?.webContents.reload());
  on("ready-to-open", () => arrivals.give((paths) => window?.webContents.send("open", paths)));
  on("set-menu", (model) => showMenu(model));
  on("appearance", (mode) => {
    if (mode === "system" || mode === "light" || mode === "dark") nativeTheme.themeSource = mode;
  });
  on("open-external", (url) => {
    if (typeof url === "string" && mayOpen(url)) void shell.openExternal(url);
    else note(`link refused: ${String(url).slice(0, 200)}`);
  });
  answer("pick-data", (folders) => {
    const what = process.platform === "darwin" ? ["openFile", "openDirectory"] : folders ? ["openDirectory"] : ["openFile"];
    return pick({ title: word("spectra", language), properties: [...what, "multiSelections"] });
  });
  answer("pick-project", async () => {
    const filters = [{ name: word("projects", language), extensions: ["ailsadesk"] }];
    return (await pick({ properties: ["openFile"], filters }))[0] ?? null;
  });
  answer("save-as", async (suggested, extensions) => {
    if (!window || typeof suggested !== "string" || !Array.isArray(extensions)) return null;
    const list = extensions.filter((e) => typeof e === "string" && /^[a-z0-9]{1,12}$/i.test(e));
    const { canceled, filePath } = await dialog.showSaveDialog(window, {
      defaultPath: join3(app.getPath("documents"), basename(suggested)),
      filters: list.length ? [{ name: list[0] === "ailsadesk" ? word("projects", language) : "", extensions: list }] : []
    });
    return canceled || !filePath ? null : filePath;
  });
  answer("info", () => ({
    system: `${{ darwin: "macOS", win32: "Windows", linux: "Linux" }[process.platform]} ${process.getSystemVersion()}, ${process.arch}`,
    shell: `Electron ${process.versions.electron}, Chromium ${process.versions.chrome}`,
    package: app.isPackaged ? process.env["APPIMAGE"] ? "AppImage" : "installed" : "development"
  }));
}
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
app.on("before-quit", (event) => {
  leaving = true;
  if (!core) return;
  event.preventDefault();
  const last = core;
  core = null;
  window?.hide();
  void last.end().then(() => {
    note("ends");
    app.quit();
  });
});
void app.whenReady().then(() => {
  openLog();
  startCore();
  servePage(where.page, session.defaultSession);
  confine(session.defaultSession);
  connect();
  showMenu(firstMenu(language));
  arrivals.add(pathsIn(app.isPackaged ? process.argv : process.argv.slice(1), process.cwd()));
  openWindow();
  nativeTheme.on("updated", () => window?.setBackgroundColor(background()));
});
