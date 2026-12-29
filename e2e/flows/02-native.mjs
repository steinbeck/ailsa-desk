/** What the system offers: menu, keys, file dialog, a folder dropped on the window, dark mode. All with real mouse and keys. */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, copyFileSync, fstatSync, mkdtempSync, openSync, readdirSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, until } from "../lib/app.mjs";

export const title = "Menu, keys, file dialog, dropping a folder, dark mode";

const mac = process.platform === "darwin";

/** The example as the folder a spectrometer leaves behind, at a place with a space and an umlaut in its name. */
function unpacked(python, archive) {
  const folder = mkdtempSync(join(tmpdir(), "Meßdaten 1 "));
  execFileSync(python, [
    "-c",
    "import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])",
    archive,
    folder,
  ]);
  return folder;
}

/** Names, content and times of everything in a folder: whoever writes there, however little, changes it. */
function fingerprint(folder) {
  const sum = createHash("sha256");
  const all = readdirSync(folder, { recursive: true, withFileTypes: true }).filter(e => e.isFile());
  for (const path of all.map(e => join(e.parentPath, e.name)).sort()) {
    const file = openSync(path, "r");
    sum.update(`${path}\0${fstatSync(file).mtimeMs}\0`);
    sum.update(readFileSync(file));
    closeSync(file);
  }
  return `${all.length} files, ${sum.digest("hex").slice(0, 16)}`;
}

/** The files a person may have one by one, in a folder of their own. */
function singles(example) {
  const folder = mkdtempSync(join(tmpdir(), "Einzelne Dateien für "));
  const jdx = join(import.meta.dirname, "../../crates/spectro-io/tests/data/jcamp/bruker-1d/1h.jdx");
  copyFileSync(jdx, join(folder, "1H Spektrum.jdx"));
  copyFileSync(example, join(folder, "Probe 1.zip"));
  return folder;
}

export default async function flow({ start, step, shot, screen, desk, folder, example, python }) {
  const data = unpacked(python, example);
  const files = singles(example);
  const before = [fingerprint(data), fingerprint(files)];
  const { page, child, close, save } = await start();
  const spectra = () => page.locator(".chip").count();
  const picture = name => join(folder, `${name}.png`);

  await step("the window is on the screen", async () => {
    await desk("front", child.pid);
    await sleep(500);
    await screen("desktop");
    assert.equal(await page.evaluate(() => document.visibilityState), "visible");
  });

  // Only the Mac has a dialog for files and folders together. Elsewhere both ways have to be in sight.
  await step("the start screen names the ways to open data", async () => {
    const names = await page.locator(".start-actions button").allTextContents();
    for (const name of mac ? ["Open spectra…"] : ["Open folder…", "Open files…"])
      assert.ok(names.includes(name), names.join(", "));
    return names.join(", ");
  });

  await step("the key for opening leads to the dialog of the system, and a folder chosen there is read", async () => {
    await desk("keys", "mod+o");
    await sleep(2500);
    await screen("dialog");
    await desk("dialog", data, picture("dialog-path"));
    await until("six spectra", async () => (await spectra()) === 6, 60_000);
    await shot(page, "opened");
  });

  await step("the native menu carries out an action", async () => {
    await desk("front", child.pid);
    await page.evaluate(() => document.querySelector(".plot-area")?.focus());
    assert.equal(await page.getByRole("tab", { selected: true }).textContent(), "Spectra");
    // Letters: Windows and Linux open menus with Alt and the underlined letter.
    if (mac) await desk("menu", child.pid, "View", "Show Correlations", picture("menu"));
    else await desk("menu", child.pid, "v", "c", picture("menu"));
    await until(
      "the correlations",
      async () => (await page.getByRole("tab", { selected: true }).textContent()) === "Correlations",
    );
  });

  if (mac)
    await step("the menu names everything once, together with what the system adds", async () => {
      // The app has just built its menu anew, because the marks in it changed; in that moment nobody can read it.
      const shown = await until("a menu that can be read", () => desk("entries", child.pid, "View"));
      const names = shown
        .split("\n")
        .map(name => name.trim())
        .filter(name => name && name !== "missing value");
      assert.ok(names.includes("Show Correlations"), names.join(", "));
      assert.equal(names.filter(name => /full screen/i.test(name)).length, 1, names.join(", "));
      assert.equal(new Set(names).size, names.length, names.join(", "));
      return `${names.length} entries`;
    });

  await step("undo from the keyboard reaches the core", async () => {
    await page.getByRole("tab", { name: "Spectra" }).click();
    await until("six spectra", async () => (await spectra()) === 6);
    await desk("front", child.pid);
    await desk("keys", "mod+z");
    await until("no spectra", async () => (await spectra()) === 0);
    await desk("keys", "mod+shift+z");
    await until("the spectra again", async () => (await spectra()) === 6);
  });

  await step("single files are chosen in the dialog as well: JCAMP-DX and a ZIP archive", async () => {
    let there = await spectra();
    for (const [name, more] of [
      ["1H Spektrum.jdx", 1],
      ["Probe 1.zip", 6],
    ]) {
      await desk("front", child.pid);
      await desk("keys", mac ? "mod+o" : "mod+i");
      await sleep(2500);
      await desk("dialog", join(files, name), picture(`dialog-${name.split(".").at(-1)}`));
      there += more;
      await until(`${there} spectra after ${name}`, async () => (await spectra()) === there, 60_000);
    }
    await shot(page, "single-files");
    return `${there} spectra`;
  });

  await step("a folder dropped on the window is read", async () => {
    const there = await spectra();
    const [width, height] = JSON.parse(await desk("size"));
    const source = spawn(python, [join(import.meta.dirname, "..", "lib", "desk.py"), "source", data, "60"], {
      stdio: ["ignore", "pipe", "inherit"],
    });
    let said = "";
    source.stdout.on("data", d => {
      said += d;
    });
    try {
      // How long Python and its window take differs much from machine to machine.
      await until("the window to drag from", () => said.includes("ready"), 40_000);
      await sleep(700);
      await screen("before-drop");
      await desk("drag", 75, 90, width * 0.5, height * 0.5);
      await until("six more spectra", async () => (await spectra()) === there + 6, 30_000);
      await screen("dropped");
    } finally {
      source.kill();
    }
  });

  await step("the app follows the system into the dark", async () => {
    const dark = () => page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
    assert.equal(await dark(), false);
    await desk("dark", 1);
    try {
      await until("dark", dark);
      await sleep(500);
      await screen("dark");
    } finally {
      await desk("dark", 0);
    }
    await until("light", async () => !(await dark()));
  });

  await step("the title bar names the project as the system does it", async () => {
    const titles = async () => JSON.parse(await desk("title", child.pid));
    const named = (name, mark) => (mac ? name : `${mark}${name} – Ailsa-Desk`);
    const seen = [];
    const wait = async wanted => {
      let last = [];
      await until(`the title “${wanted}”`, async () => {
        last = await titles();
        return last.includes(wanted);
      }).catch(e => {
        throw new Error(`${e.message}; there is: ${last.join(", ")}`);
      });
      seen.push(wanted);
    };
    await wait(named("Untitled", "*"));
    await save(join(mkdtempSync(join(tmpdir(), "Projekte ")), "Größte Probe.ailsadesk"));
    await wait(named("Größte Probe", ""));
    await screen("title");
    return seen.join(", ");
  });

  await step("it ends in order", async () => assert.equal(await close(), 0));

  await step("nothing was changed in the folders the data came from", async () => {
    assert.deepEqual([fingerprint(data), fingerprint(files)], before);
    return before.join("; ");
  });
}
