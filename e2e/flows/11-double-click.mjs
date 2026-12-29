/**
 * A project opened by the system itself, as after a double click: `open`, the shell of Windows, `xdg-open`. Nobody tells the
 * system which program to take, so this shows that the installed package registered itself. The app is started without any
 * option and without a debugging port; what it did is read from its own list of recent projects, its log and pictures.
 */
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { ask, sleep, until, usualData } from "../lib/app.mjs";

export const title = "A project opened by a double click, through the system";

const INSTALLED = { darwin: /^\/Applications\//, win32: /Programs[\\/]ailsa-desk/i, linux: /^\/opt\/Ailsa-Desk\// };

export const skip = ({ program }) => {
  if (!INSTALLED[process.platform]?.test(program)) return "this copy is not installed, so the system does not know it";
  return existsSync(usualData()) ? "the usual data folder exists and may belong to somebody" : false;
};

function doubleClick(file) {
  if (process.platform === "darwin") execFileSync("open", [file]);
  else if (process.platform === "win32")
    execFileSync("powershell", ["-NoProfile", "-Command", "Invoke-Item -LiteralPath $env:CLICKED"], {
      env: { ...process.env, CLICKED: file },
    });
  else execFileSync("xdg-open", [file], { stdio: "ignore", timeout: 30_000 });
}

/** Shows the file in the file manager, for a picture of its icon. Linux has none on the test machine. */
function reveal(file) {
  if (process.platform === "darwin") execFileSync("open", ["-R", file]);
  // Explorer always says that it failed.
  if (process.platform === "win32")
    try {
      execFileSync("explorer.exe", [`/select,"${file}"`], { windowsVerbatimArguments: true });
    } catch {}
}

export default async function flow({ start, step, screen, stopByLog, example }) {
  const folder = mkdtempSync(join(tmpdir(), "Projekte & mehr "));
  const first = join(folder, "Größte Probe.ailsadesk");
  const second = join(folder, "zweite.ailsadesk");
  const data = usualData();
  const log = join(data, "logs", "desktop.log");
  const said = () => (existsSync(log) ? readFileSync(log, "utf8") : "");
  const recent = () => {
    const file = join(data, "core", "recent.json");
    return existsSync(file) ? readFileSync(file, "utf8").normalize("NFC") : "";
  };

  await step("a project is made", async () => {
    const { page, close } = await start({ files: [example] });
    await until("six spectra", async () => (await page.locator(".chip").count()) === 6, 60_000);
    await ask(page, "project.save_as", { path: first });
    await until("the project file", () => existsSync(first));
    assert.equal(await close(), 0);
    copyFileSync(first, second);
  });

  try {
    if (process.platform !== "linux")
      await step("the file manager shows it with its icon", async () => {
        reveal(first);
        await sleep(4000);
        await screen("icon");
      });
    else
      await step("a file manager would show it with its icon", async () => {
        const script = join(import.meta.dirname, "..", "linux", "fileicon.py");
        const [type, name, picture] = execFileSync("/usr/bin/python3", [script, first], { encoding: "utf8" }).split(
          "\n",
        );
        assert.equal(type, "application/x-ailsa-desk-project");
        assert.equal(name, "Ailsa-Desk project");
        assert.match(picture, /\/hicolor\/48x48\/mimetypes\/application-x-ailsa-desk-project\.png$/);
        return picture;
      });

    await step("a double click starts the app with the project", async () => {
      doubleClick(first);
      await until("the project in the list of recent ones", () => recent().includes("Größte Probe"), 90_000);
      await until("its page", () => said().includes("the page is there"));
      await sleep(4000);
      await screen("first");
    });

    await step("a second one opens in the app that is running", async () => {
      doubleClick(second);
      await until("the other project", () => recent().includes("zweite"), 60_000);
      await sleep(3000);
      await screen("second");
      assert.equal(said().match(/ starts, /g).length, 1, said());
    });
  } finally {
    await stopByLog(log);
    // This folder was made by this flow, see `skip`.
    rmSync(data, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  }
}
