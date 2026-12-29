/** From this version to the next: asked first, loaded, checked, exchanged. A changed package is refused. */
import assert from "node:assert/strict";
import {
  appendFileSync,
  chmodSync,
  copyFileSync,
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, until, usualData } from "../lib/app.mjs";
import { playGitHub } from "../lib/github.mjs";

export const title = "Update to the next version, from a page of releases played on this computer";

/** Folder with the next version, made together with the packages under test; without it there is nothing to do. */
export const skip = ({ next }) => (next ? false : "no next version given (--next)");

/** Hosts this flow agrees to talk to, by saying yes. */
export const agreed = ["github.com"];

export default async function flow({ start, step, shot, screen, next, program, packages, stopByLog, folder }) {
  const names = readdirSync(next);
  const files = Object.fromEntries(names.map(n => [n, join(next, n)]));
  const { version } = JSON.parse(readFileSync(files["update.json"], "utf8"));
  // After an update the system starts the app by itself, so this flow uses the usual folder.
  const data = usualData();
  assert.ok(!existsSync(data), `${data} exists already; this flow would change it`);
  const github = await playGitHub(files);
  // A deb belongs to the package manager. The AppImage is the package that renews itself.
  let app = program;
  if (process.platform === "linux") {
    app = join(mkdtempSync(join(tmpdir(), "Meine Programme ")), "Ailsa-Desk.AppImage");
    copyFileSync(
      join(
        packages,
        readdirSync(packages).find(n => n.endsWith(".AppImage")),
      ),
      app,
    );
    chmodSync(app, 0o755);
  }
  const log = join(data, "logs", "desktop.log");
  try {
    const { page } = await start({ program: app, data, switches: github.switches });

    await step("nothing goes over the network before the question is answered", async () => {
      await page.getByText(/Shall the app look for new versions/).waitFor();
      await shot(page, "question");
      await sleep(2000);
      assert.deepEqual(github.state.asked, []);
    });

    await step("a yes that leads nowhere is told, with the reason, here and in the log", async () => {
      // linux/alone.sh records what leaves the computer; from now on this is no surprise.
      if (process.env.AGREED) appendFileSync(process.env.AGREED, `${Date.now() / 1000} ${agreed[0]}\n`);
      github.state.gone = true;
      await page.getByRole("button", { name: "Yes, look for them" }).click();
      await page.getByRole("button", { name: /^Looking for new versions failed/ }).click();
      await page.getByText(/could not be reached/).waitFor();
      await page.getByText("the server answered with error 404").waitFor();
      assert.match(readFileSync(log, "utf8"), /no new version \(unreachable\): the server answered with error 404/);
      await shot(page, "failed");
      github.state.gone = false;
    });

    await step("the next attempt brings the offer with its text", async () => {
      await page.getByRole("button", { name: "Try again" }).click();
      await page.getByRole("button", { name: /^Load it/ }).waitFor();
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: `Version ${version} is there` }).click();
      await page.getByRole("button", { name: /^Load it/ }).waitFor();
      await shot(page, "offer");
      assert.ok(
        github.state.asked.every(a => a.startsWith("github.com/steinbeck/ailsa-desk/releases/latest/download/")),
      );
    });

    await step("a package changed on the way is refused", async () => {
      github.state.damage =
        process.platform === "darwin" ? ".zip" : process.platform === "win32" ? ".exe" : ".AppImage";
      await page.getByRole("button", { name: /^Load it/ }).click();
      await page.getByText(/damaged or was changed/).waitFor({ timeout: 120_000 });
      assert.match(readFileSync(log, "utf8"), /no new version \(damaged\)/, "the log does not say why");
      await shot(page, "refused");
      github.state.damage = null;
    });

    await step("the right one is loaded, installed and started", async () => {
      await page.getByRole("button", { name: "Try again" }).click();
      await page.getByRole("button", { name: /^Load it/ }).click();
      await page.getByRole("button", { name: "Install and restart" }).waitFor({ timeout: 120_000 });
      await shot(page, "ready");
      await page.getByRole("button", { name: "Install and restart" }).click();
      const said = () => (existsSync(log) ? readFileSync(log, "utf8") : "");
      await until(`version ${version} in the log`, () => said().includes(`Ailsa-Desk ${version} starts`), 180_000);
      if (process.platform !== "win32")
        await until("the end of the old version", () => said().includes("is removed"), 60_000);
      await sleep(4000);
      await screen("after-update");
      assert.ok(!/update failed|unexpected|core lost|page gone/.test(said()), said());
    });
  } finally {
    github.end();
    await stopByLog(log);
    if (existsSync(log)) copyFileSync(log, join(folder, "both-versions.log"));
    // This folder was made by this flow, see above.
    rmSync(data, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  }
}
