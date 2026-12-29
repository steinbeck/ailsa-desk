/**
 * The published app renews itself from the real page of the releases, with the real keys. Only in the workflow "Real update",
 * which installs an older release and says which one is the latest. If the installed one is the latest itself, the app has to
 * say so: that needs the real description, and the app believes it only if the signature fits.
 */
import assert from "node:assert/strict";
import { chmodSync, copyFileSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, until, usualData } from "../lib/app.mjs";

export const title = "The published app renews itself";

export const skip = ({ latest }) => (latest ? false : "no published version given (--latest)");

/** Where GitHub keeps the files of a release. */
export const agreed = ["github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"];

export default async function flow({
  start,
  step,
  shot,
  screen,
  latest,
  program,
  packages,
  example,
  stopByLog,
  folder,
}) {
  const data = usualData();
  assert.ok(!existsSync(data), `${data} exists already; this flow would change it`);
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
  const said = () => (existsSync(log) ? readFileSync(log, "utf8") : "");
  const project = join(mkdtempSync(join(tmpdir(), "Projekte ")), "vor dem Update.ailsadesk");
  try {
    const { page, save, close } = await start({ program: app, data, files: [example] });
    const installed = / Ailsa-Desk (\S+) starts/.exec(said())?.[1];

    await step("a project is made with the installed version", async () => {
      await until("six spectra", async () => (await page.locator(".chip").count()) === 6, 60_000);
      await save(project);
      await until("the project file", () => existsSync(project));
      return `version ${installed}`;
    });

    const look = async () => {
      await page.keyboard.press("ControlOrMeta+K");
      await page.keyboard.type("Look for a new version");
      await page.getByText("Look for a new version…", { exact: true }).waitFor();
      await page.keyboard.press("Enter");
    };

    /** GitHub now and then refuses a connection. The app says so and offers to try again; a person would, and so do we. */
    let refused = 0;
    const reach = async (wanted, patience, resume = async () => {}) => {
      const again = page.getByRole("button", { name: "Try again" });
      for (;;) {
        await wanted.or(again).first().waitFor({ timeout: patience });
        if (await wanted.isVisible()) return;
        if (++refused > 3) throw new Error(await page.getByRole("dialog").innerText());
        console.log(`  refused: ${(await page.getByRole("dialog").innerText()).replaceAll("\n", " ")}`);
        await sleep(5000);
        await again.click();
        await resume();
      }
    };

    if (installed === latest) {
      await step("the app asks the real page and says that it is the latest", async () => {
        await look();
        await reach(page.getByText(`Version ${latest} is the latest one.`), 60_000);
        await shot(page, "latest");
        assert.equal(await close(), 0);
        return `no update to be seen yet; tried again ${refused} times`;
      });
      return;
    }

    await step("it offers the version that is published", async () => {
      await look();
      await reach(page.getByRole("button", { name: /^Load it/ }), 60_000);
      await page.getByText(`Version ${latest} is there.`).waitFor();
      await shot(page, "offer");
    });

    await step("loads it, installs it and starts it", async () => {
      const load = () => page.getByRole("button", { name: /^Load it/ }).click({ timeout: 60_000 });
      await load();
      await reach(page.getByRole("button", { name: "Install and restart" }), 300_000, load);
      await shot(page, "ready");
      await page.getByRole("button", { name: "Install and restart" }).click();
      await until(`version ${latest} in the log`, () => said().includes(`Ailsa-Desk ${latest} starts`), 240_000);
      if (process.platform !== "win32")
        await until("the end of the old version", () => said().includes("is removed"), 60_000);
      await sleep(5000);
      await screen("after-update");
      assert.ok(!/update failed|unexpected|core lost|page gone/.test(said()), said());
      return `from ${installed} to ${latest}; tried again ${refused} times`;
    });
    await stopByLog(log);
    await sleep(2000);

    await step("the new version opens the project of the old one", async () => {
      const after = await start({ program: app, data, files: [project] });
      await until("six spectra", async () => (await after.page.locator(".chip").count()) === 6, 60_000);
      await shot(after.page, "old-project");
      assert.equal([...said().matchAll(/ Ailsa-Desk (\S+) starts/g)].at(-1)[1], latest);
      assert.equal(await after.close(), 0);
    });
  } finally {
    await stopByLog(log);
    if (existsSync(log)) copyFileSync(log, join(folder, "both-versions.log"));
    // This folder was made by this flow, see above.
    rmSync(data, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  }
}
