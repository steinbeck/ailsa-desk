/** Files handed over by the system: a project by double click, and one more while the app is already open. */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, until } from "../lib/app.mjs";

export const title = "A project opened from outside, at the start and while the app is running";

/** Sends the core a request of its own, as the page does. The page ignores answers it did not ask for. */
const ask = (page, method, params) =>
  page.evaluate(
    ([name, what]) => {
      const json = new TextEncoder().encode(JSON.stringify({ id: 900_000_000, method: name, params: what }));
      const frame = new Uint8Array(json.length + 1);
      frame.set(json, 1);
      window.ailsaDesk.send(frame);
    },
    [method, params],
  );

export default async function flow({ start, step, shot, program, example }) {
  const folder = mkdtempSync(join(tmpdir(), "Projekte & mehr "));
  const project = join(folder, "Größte Probe.ailsadesk");
  const second = join(folder, "zweite.ailsadesk");
  const spectra = page => page.locator(".chip").count();
  const name = page => page.locator(".save-name").textContent({ timeout: 2000 });

  await step("spectra given on the command line are read", async () => {
    const { page, close } = await start({ files: [example] });
    await until("six spectra", async () => (await spectra(page)) === 6, 60_000);
    await ask(page, "project.save_as", { path: project });
    await until("the project file", () => existsSync(project));
    await until("its name in the window", async () => (await name(page)) === "Größte Probe");
    assert.equal(await close(), 0);
  });
  copyFileSync(project, second);

  await step("a double click on a project opens it", async () => {
    const { page, data, close } = await start({ files: [project] });
    await until("its name", async () => (await name(page)) === "Größte Probe", 30_000);
    await until("its spectra", async () => (await spectra(page)) === 6);
    await shot(page, "opened");

    // The system starts the app once more; the running one takes over the file, and the new one leaves.
    const other = spawn(program, [`--user-data-dir=${data}`, second], { stdio: "ignore" });
    const code = await new Promise(done => other.once("exit", done));
    assert.equal(code, 0);
    await until("the other project in the same window", async () => (await name(page)) === "zweite", 30_000);
    await sleep(500);
    await shot(page, "second");
    assert.equal(await close(), 0);
  });
}
