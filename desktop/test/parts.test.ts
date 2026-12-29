import assert from "node:assert/strict";
import { mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import type { MenuModel } from "../../ui/src/core/transport.ts";
import { Arrivals, pathsIn } from "../src/arrivals.ts";
import { Core } from "../src/core.ts";
import { FrameReader, lengthOf } from "../src/frames.ts";
import { placeOn, readKept } from "../src/keepWindow.ts";
import { HOME, isPage, mayOpen } from "../src/links.ts";
import { template, withLetters } from "../src/menu.ts";
import { pickProperties } from "../src/pick.ts";
import { coreEnvironment, places, referenceFolder } from "../src/places.ts";

const wire = (...frames: number[][]) =>
  Buffer.concat(frames.flatMap(f => [lengthOf(Uint8Array.from(f)), Buffer.from(f)]));

test("frames are found however the stream is cut", () => {
  const frames = [[0, 123], [1, 2, 3, 4, 5, 6, 7], [0]];
  const stream = wire(...frames);
  for (let size = 1; size <= stream.length; size++) {
    const found: number[][] = [];
    const reader = new FrameReader(f => found.push([...f]));
    for (let at = 0; at < stream.length; at += size) reader.take(stream.subarray(at, at + size));
    assert.deepEqual(found, frames);
  }
});

test("a frame does not drag other memory along", () => {
  let found: Uint8Array | undefined;
  new FrameReader(f => {
    found = f;
  }).take(wire([1, 2, 3]));
  assert.equal(found?.buffer.byteLength, 3);
});

test("an unreasonable length is an error, not a huge buffer", () => {
  assert.throws(() => new FrameReader(() => {}).take(Buffer.from([255, 255, 255, 255, 0])));
  assert.throws(() => new FrameReader(() => {}).take(Buffer.from([0, 0, 0, 0])));
});

/** A program that behaves like the core as far as the shell can see. */
function pretend(script: string, heard: string[]) {
  return new Core(process.execPath, ["-e", script], process.env, {
    frame: f => heard.push(`frame ${[...f].join()}`),
    said: t => heard.push(`said ${t.trim()}`),
    lost: r => heard.push(`lost ${r}`),
  });
}

test("the core may finish its work before the app ends", async () => {
  const heard: string[] = [];
  const core = pretend(
    "process.stdin.on('data',()=>{}).on('end',()=>setTimeout(()=>{process.stderr.write('saved');process.exitCode=0},300))",
    heard,
  );
  core.send(Uint8Array.of(0, 1));
  await core.end();
  assert.deepEqual(heard, ["said saved"]);
});

test("a core that does not end is stopped", async () => {
  const heard: string[] = [];
  const core = pretend("setInterval(()=>{},1000)", heard);
  const start = Date.now();
  await core.end(400);
  assert.ok(Date.now() - start < 3000);
  assert.deepEqual(heard, []);
});

test("a core that dies or is missing is reported once", async () => {
  const heard: string[] = [];
  pretend("process.exit(3)", heard);
  new Core(
    "/no/such/program",
    [],
    {},
    {
      frame: () => {},
      said: () => {},
      lost: r => heard.push(r.includes("ENOENT") ? "missing" : r),
    },
  );
  await new Promise(done => setTimeout(done, 1500));
  assert.deepEqual(heard.sort(), ["lost ended with code 3", "missing"]);
});

test("nonsense from the core ends it", async () => {
  const heard: string[] = [];
  pretend("process.stdout.write(Buffer.alloc(8,255));setInterval(()=>{},1000)", heard);
  await new Promise(done => setTimeout(done, 1500));
  assert.match(heard.join("|"), /unreasonable frame length.*lost ended by SIGTERM/);
});

test("the page is recognised by its address, and only the page", () => {
  assert.ok(isPage(`${HOME}/index.html`));
  for (const other of ["app://other/index.html", "https://ailsa-desk/", "about:blank", "file:///ailsa-desk", ""])
    assert.ok(!isPage(other), other);
});

test("only known places are opened in the browser", () => {
  for (const good of [
    "https://github.com/steinbeck/ailsa-desk",
    "https://github.com/steinbeck/ailsa-desk/issues/new?title=x",
    "https://doi.org/10.57992/nmrxiv.p232.s3041",
  ])
    assert.ok(mayOpen(good), good);
  for (const bad of [
    "http://doi.org/10.1",
    "https://doi.org.example.com/",
    "https://github.com/steinbeck/ailsa-desktop",
    "https://github.com/someone/else",
    "https://github.com/steinbeck/ailsa-desk/../../someone/else",
    "https://user@doi.org/",
    // Put together here, so that no scanner takes the example for an account.
    `https://${["user", "word"].join(":")}@doi.org/`,
    `https://${["", "word"].join(":")}@doi.org/`,
    "https://doi.org:8443/",
    "file:///etc/passwd",
    "javascript:alert(1)",
    "smb://server/share",
    "",
  ])
    assert.ok(!mayOpen(bad), bad);
});

test("every address in the interface may be opened", () => {
  const page = join(import.meta.dirname, "..", "..", "ui", "src");
  const files = readdirSync(page, { recursive: true, encoding: "utf8" }).filter(f => /\.tsx?$/.test(f));
  const found = files.flatMap(f => [...readFileSync(join(page, f), "utf8").matchAll(/["'`](https:\/\/[^"'`]+)/g)]);
  assert.ok(found.length > 3);
  for (const [, address = ""] of found) assert.ok(mayOpen(address.replaceAll(/\$\{[^}]*\}/g, "x")), address);
});

test("the command line hands over what exists, without switches", () => {
  const folder = mkdtempSync(join(tmpdir(), "Prüfung mit Leerzeichen "));
  writeFileSync(join(folder, "a b.ailsadesk"), "");
  assert.deepEqual(pathsIn(["app", "--flag", "a b.ailsadesk", "missing.zip", "."], folder), [
    join(folder, "a b.ailsadesk"),
  ]);
});

test("files that arrive one by one before the page is ready come together", async () => {
  const got: string[][] = [];
  const arrivals = new Arrivals();
  arrivals.add(["a"]);
  arrivals.add(["b"]);
  arrivals.give(p => got.push(p));
  arrivals.add(["c"]);
  await new Promise(done => setTimeout(done, 200));
  assert.deepEqual(got, [["a", "b", "c"]]);
});

test("the window comes back where it can be reached and never larger than the screen", () => {
  const area = { x: 0, y: 25, width: 1024, height: 700 };
  assert.deepEqual(placeOn(area, null), { x: 0, y: 25, width: 1024, height: 700 });
  const at = (x: number, y: number) => ({ bounds: { x, y, width: 900, height: 600 }, maximized: false });
  assert.deepEqual(placeOn(area, at(60, 40)), { x: 60, y: 40, width: 900, height: 600 });
  assert.deepEqual(placeOn(area, at(5000, 40)), { x: 62, y: 75, width: 900, height: 600 });
  assert.equal(readKept("{"), null);
  assert.equal(readKept('{"bounds":{"x":1}}'), null);
});

const model: MenuModel = {
  language: "de",
  menus: [
    {
      id: "file",
      label: "Ablage",
      items: [
        { id: "project.open", label: "Projekt öffnen…", enabled: true, accelerator: "CmdOrCtrl+O" },
        { id: "about", label: "Über und Lizenzen", enabled: true },
      ],
    },
    {
      id: "edit",
      label: "Bearbeiten",
      items: [
        { id: "undo", label: "Rückgängig: H & C zuordnen", enabled: true, accelerator: "CmdOrCtrl+Z" },
        { id: "redo", label: "Wiederholen", enabled: false },
        { id: "settings", label: "Einstellungen…", enabled: true },
      ],
    },
    { id: "view", label: "Ansicht", items: [{ id: "dark", label: "Dunkel", enabled: true, checked: true }] },
    { id: "help", label: "Hilfe", items: [] },
  ],
};
type Shown = { label?: string; role?: string; id?: string; submenu?: Shown[]; click?: () => void; checked?: boolean };

test("the Mac gets an app menu with settings, and a window menu before help", () => {
  const menus = template(model, "darwin", () => {}) as Shown[];
  assert.deepEqual(
    menus.map(m => m.label),
    ["Ailsa-Desk", "Ablage", "Bearbeiten", "Ansicht", "Fenster", "Hilfe"],
  );
  const app = menus[0]?.submenu?.map(i => i.label ?? "-");
  assert.deepEqual(app?.slice(0, 4), ["Über Ailsa-Desk", "-", "Einstellungen…", "-"]);
  assert.ok(!menus[2]?.submenu?.some(i => i.id === "settings"));
});

test("the Mac offers recent projects right after opening one", () => {
  const items = (platform: NodeJS.Platform) =>
    ((template(model, platform, () => {}) as Shown[]).find(m => m.id === "file")?.submenu ?? []).map(
      i => i.id ?? i.role,
    );
  assert.deepEqual(items("darwin").slice(0, 2), ["project.open", "recentDocuments"]);
  assert.ok(!items("win32").includes("recentDocuments"));
});

test("full screen is left to the Mac, which adds it itself, and offered elsewhere", () => {
  const offered = (platform: NodeJS.Platform) =>
    (template(model, platform, () => {}) as Shown[])
      .find(m => m.id === "view")
      ?.submenu?.some(i => i.role === "togglefullscreen");
  assert.equal(offered("darwin"), false);
  assert.equal(offered("win32"), true);
  assert.equal(offered("linux"), true);
});

test("undo keeps its name, the clipboard follows it, and the page hears what was chosen", () => {
  const chosen: string[] = [];
  const edit = (template(model, "darwin", id => chosen.push(id)) as Shown[])[2]?.submenu ?? [];
  assert.deepEqual(
    edit.map(i => i.id ?? i.role ?? "-"),
    ["undo", "redo", "-", "cut", "copy", "paste", "selectAll"],
  );
  assert.equal(edit[0]?.label, "Rückgängig: H && C zuordnen");
  edit[0]?.click?.();
  assert.deepEqual(chosen, ["undo"]);
});

test("on Windows every entry has a letter of its own within its menu", () => {
  const letters = (list: Shown[]) =>
    list.filter(i => i.label).map(i => i.label?.match(/&(?!&)([\p{L}\d])/u)?.[1]?.toLowerCase());
  const menus = template(model, "win32", () => {}) as Shown[];
  for (const list of [menus, ...menus.map(m => m.submenu ?? [])]) {
    const found = letters(list);
    assert.ok(!found.includes(undefined), JSON.stringify(list.map(i => i.label)));
    assert.equal(new Set(found).size, found.length);
  }
  assert.equal(withLetters([{ label: "A" }, { label: "A" }])[1]?.label, "A");
});

test("the packaged core sees no settings meant for development", () => {
  assert.deepEqual(coreEnvironment(true, { PATH: "/bin", AILSA_DESK_LSD: "/tmp/evil" }), { PATH: "/bin" });
  assert.match(places(true, "/r", "/r/app.asar/out", {}).core, /^[/\\]r[/\\]bin[/\\]ailsa-desk-core/);
});

test("the large database stays on this computer under Windows", () => {
  const [flag, folder] = referenceFolder("win32", { LOCALAPPDATA: "C:/Users/Zoë/AppData/Local" });
  assert.equal(flag, "--reference");
  assert.match(folder ?? "", /Local[/\\]Ailsa-Desk[/\\]reference$/);
  assert.deepEqual(referenceFolder("win32", {}), []);
  assert.deepEqual(referenceFolder("darwin", { LOCALAPPDATA: "x" }), []);
});

test("files can be chosen on every system, and only the Mac offers files and folders in one dialog", () => {
  for (const platform of ["darwin", "win32", "linux"] as const) {
    assert.ok(pickProperties("files", platform).includes("openFile"), platform);
    assert.ok(!pickProperties("files", platform).includes("openDirectory"), platform);
    assert.deepEqual(pickProperties("folders", platform), ["openDirectory", "multiSelections"]);
  }
  assert.deepEqual(pickProperties("either", "darwin").slice(0, 2), ["openFile", "openDirectory"]);
  assert.ok(!pickProperties("either", "win32").includes("openDirectory"));
  assert.deepEqual(pickProperties({ odd: true }, "linux"), ["openFile", "multiSelections"]);
});
