/**
 * Own updater: a manifest signed with Ed25519 names version, size and SHA-512 of each package.
 * It does not depend on the operating system's code signature, so it also works for ad hoc signed macOS builds.
 */
import { createHash, createPublicKey, verify } from "node:crypto";
import { execFile, spawn } from "node:child_process";
import { chmod, mkdtemp, readdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { tmpdir } from "node:os";
import { promisify } from "node:util";

const run = promisify(execFile);
const newer = (a, b) => { const x = a.split(".").map(Number), y = b.split(".").map(Number); for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false; };

async function get(url, limit) {
  const r = await fetch(url, { redirect: "error" });
  if (!r.ok) throw new Error(`${r.status} for ${url}`);
  const b = Buffer.from(await r.arrayBuffer());
  if (b.length > limit) throw new Error("answer larger than announced");
  return b;
}

export async function update({ base, keyFile, current, say, quit, relaunch }) {
  const raw = await get(`${base}/manifest.json`, 1 << 20), sig = await get(`${base}/manifest.sig`, 64);
  if (!verify(null, raw, createPublicKey(await readFile(keyFile)), sig)) throw new Error("the manifest signature does not match");
  const m = JSON.parse(raw), f = m.files[`${process.platform}-${process.arch}`];
  if (!newer(m.version, current)) return say(`Version ${current} is up to date`);
  if (!f) throw new Error("no package for this system");
  say(`Downloading ${m.version}`);
  const pkg = await get(`${base}/${encodeURIComponent(f.name)}`, f.size);
  if (pkg.length !== f.size || createHash("sha512").update(pkg).digest("base64") !== f.sha512) throw new Error("the package does not match the manifest");
  say(`Installing ${m.version}`);

  if (process.platform === "darwin") {
    const app = dirname(dirname(dirname(process.execPath))); // X.app/Contents/MacOS/X
    // Unpack next to the installed app: a rename only works within one volume.
    const work = await mkdtemp(join(dirname(app), ".spike-update-"));
    try {
      await writeFile(join(work, "p.zip"), pkg);
      await run("/usr/bin/ditto", ["-x", "-k", join(work, "p.zip"), join(work, "new")]);
      const name = (await readdir(join(work, "new"))).find((n) => n.endsWith(".app"));
      await run("/usr/bin/codesign", ["--verify", "--deep", "--strict", join(work, "new", name)]);
      await rename(app, join(work, "old.app"));
      try { await rename(join(work, "new", name), app); } catch (e) { await rename(join(work, "old.app"), app); throw e; }
    } finally { await rm(work, { recursive: true, force: true }).catch(() => {}); }
    relaunch();
  } else if (process.platform === "win32") {
    const exe = join(await mkdtemp(join(tmpdir(), "spike-update-")), "setup.exe");
    await writeFile(exe, pkg);
    spawn(exe, ["--updated", "/S", "--force-run"], { detached: true, stdio: "ignore" }).unref();
    quit();
  } else {
    const target = process.env.APPIMAGE;
    if (!target) throw new Error("only the AppImage updates itself; deb and rpm belong to the package manager");
    const tmp = `${target}.new`;
    await writeFile(tmp, pkg); await chmod(tmp, 0o755); await rename(tmp, target);
    // Not app.relaunch: its helper lives in the mounted old image, which disappears when this process ends.
    const { APPIMAGE, APPDIR, ...rest } = process.env;
    spawn(target, process.argv.slice(1), { detached: true, stdio: "ignore", env: rest }).unref();
    quit();
  }
}
