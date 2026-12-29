/**
 * Puts the new version in place of the old one. The old one is only set aside; the new one removes it once its page is
 * there, and if that does not happen twice in a row, the old one comes back.
 */
import { execFile, spawn } from "node:child_process";
import {
  accessSync,
  chmodSync,
  constants,
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import * as usual from "node:fs/promises";
import { createRequire } from "node:module";
import { basename, dirname, join } from "node:path";
import { promisify } from "node:util";
import { Said } from "../reason.ts";

const run = promisify(execFile);

// Electron's own file functions take an .asar file for a folder and cannot remove the one inside an old version of the app.
const { copyFile, rename, rm }: typeof usual = process.versions["electron"]
  ? createRequire(import.meta.url)("original-fs").promises
  : usual;

/** How this copy of the app can be renewed: by itself, or only by fetching the package from the page of the release. */
export type Way =
  { kind: "mac"; app: string } | { kind: "windows" } | { kind: "appimage"; file: string } | { kind: "visit" };

function writable(path: string): boolean {
  try {
    accessSync(path, constants.W_OK);
    return true;
  } catch {
    return false;
  }
}

export function wayFor(platform: NodeJS.Platform, program: string, env: NodeJS.ProcessEnv): Way {
  if (platform === "win32") return { kind: "windows" };
  if (platform === "darwin") {
    const app = dirname(dirname(dirname(program)));
    // An app started from the disk image or straight from the downloads runs from a place where nothing can be changed.
    const fixed = app.includes("/AppTranslocation/") || app.startsWith("/Volumes/");
    return app.endsWith(".app") && !fixed && writable(app) && writable(dirname(app))
      ? { kind: "mac", app }
      : { kind: "visit" };
  }
  const file = env["APPIMAGE"];
  // deb and rpm belong to the package manager.
  return file && writable(file) && writable(dirname(file)) ? { kind: "appimage", file } : { kind: "visit" };
}

/** Left for the next start, beside the kept old version. */
export interface Pending {
  from: string;
  to: string;
  /** Where the app is, and where the old version waits. */
  place: string;
  old: string;
  starts: number;
}

/** Everything but the start of the new version. The core must have ended. Returns how to start it. */
export async function install(way: Way, packed: string, from: string, to: string, note: string): Promise<() => void> {
  const remember = (place: string, old: string) => {
    const pending: Pending = { from, to, place, old, starts: 0 };
    writeFileSync(note, JSON.stringify(pending));
  };
  switch (way.kind) {
    case "mac": {
      // Beside the app, because a folder can only be exchanged within the same disk.
      const work = mkdtempSync(join(dirname(way.app), ".ailsa-desk-"));
      try {
        await run("/usr/bin/ditto", ["-x", "-k", packed, join(work, "new")]);
        const name = readdirSync(join(work, "new")).find(n => n.endsWith(".app"));
        if (!name) throw new Said("there is no app in the package", "im Paket ist keine App");
        const fresh = join(work, "new", name);
        await run("/usr/bin/codesign", ["--verify", "--deep", "--strict", fresh]);
        const [before, after] = await Promise.all([team(way.app), team(fresh)]);
        // Once the app is signed by a person, nobody else's app may take its place.
        if (before && before !== after)
          throw new Said(
            `signed by ${after ?? "nobody"} instead of ${before}`,
            `signiert von ${after ?? "niemandem"} statt von ${before}`,
          );
        const old = join(work, "old.app");
        await rename(way.app, old);
        try {
          await rename(fresh, way.app);
        } catch (e) {
          await rename(old, way.app);
          throw e;
        }
        remember(way.app, old);
      } catch (e) {
        await rm(work, { recursive: true, force: true });
        throw e;
      }
      return () => launch("/usr/bin/open", ["-n", way.app]);
    }
    case "windows":
      // The installer sets the old version aside itself and puts it back if something fails.
      return () => launch(packed, ["--updated", "/S", "--force-run"]);
    case "appimage": {
      const fresh = `${way.file}.new`;
      const old = `${way.file}.old`;
      await copyFile(packed, fresh);
      chmodSync(fresh, 0o755);
      await rename(way.file, old);
      try {
        await rename(fresh, way.file);
      } catch (e) {
        await rename(old, way.file);
        throw e;
      }
      remember(way.file, old);
      return () => launch(way.file, []);
    }
    case "visit":
      throw new Said("this copy cannot renew itself", "diese Kopie kann sich nicht selbst erneuern");
  }
}

function launch(program: string, args: string[]): void {
  // An AppImage tells its children where it is mounted; the new one is mounted elsewhere.
  const { APPIMAGE: _file, APPDIR: _folder, ARGV0: _name, ...env } = process.env;
  spawn(program, args, { detached: true, stdio: "ignore", env }).unref();
}

async function team(app: string): Promise<string | null> {
  const { stderr } = await run("/usr/bin/codesign", ["-dv", app]);
  const found = /^TeamIdentifier=(.+)$/m.exec(stderr)?.[1];
  return found && found !== "not set" ? found : null;
}

function readPending(note: string): Pending | null {
  try {
    return JSON.parse(readFileSync(note, "utf8")) as Pending;
  } catch {
    return null;
  }
}

/** At every start. Returns how to start the old version again if the new one has failed twice. */
export async function atStart(note: string, version: string): Promise<(() => void) | null> {
  const pending = readPending(note);
  if (!pending || pending.to !== version || !existsSync(pending.old)) return null;
  if (pending.starts < 2) {
    writeFileSync(note, JSON.stringify({ ...pending, starts: pending.starts + 1 }));
    return null;
  }
  const failed = `${pending.old}.failed`;
  await rename(pending.place, failed);
  await rename(pending.old, pending.place);
  await rm(note, { force: true });
  await rm(failed, { recursive: true, force: true });
  return () =>
    process.platform === "darwin" ? launch("/usr/bin/open", ["-n", pending.place]) : launch(pending.place, []);
}

/** Once the page of the new version is there: the old one is no longer needed. */
export async function afterStart(note: string, version: string): Promise<boolean> {
  const pending = readPending(note);
  if (!pending || pending.to !== version) return false;
  await rm(note, { force: true });
  const work = dirname(pending.old);
  const [whole, beside] = basename(work).startsWith(".ailsa-desk-") ? [work, dirname(work)] : [pending.old, work];
  // Only what this file put there itself, whatever the note says.
  const ours = beside === dirname(pending.place) && (whole === work || pending.old === `${pending.place}.old`);
  if (ours) await rm(whole, { recursive: true, force: true });
  return ours;
}
