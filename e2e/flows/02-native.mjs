/** What the system offers: menu, keys, file dialog, a folder dropped on the window, dark mode. All with real mouse and keys. */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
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

export default async function flow({ start, step, shot, screen, desk, folder, example, python }) {
  const data = unpacked(python, example);
  const { page, child, close } = await start();
  const spectra = () => page.locator(".chip").count();
  const picture = name => join(folder, `${name}.png`);

  await step("the window is on the screen", async () => {
    await desk("front", child.pid);
    await sleep(500);
    await screen("desktop");
    assert.equal(await page.evaluate(() => document.visibilityState), "visible");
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

  await step("a folder dropped on the window is read", async () => {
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
      await until("twelve spectra", async () => (await spectra()) === 12, 30_000);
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

  await step("it ends in order", async () => assert.equal(await close(), 0));
}
