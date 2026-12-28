/** Where things are, in the packaged app and during development. */
import { existsSync } from "node:fs";
import { join } from "node:path";

export interface Places {
  /** The built page. */
  page: string;
  core: string;
  /** Holds `engines/bin`, `chem`, `example`; see `ailsa-desk-core --help`. */
  resources: string;
}

export function places(packaged: boolean, resourcesPath: string, here: string, env: NodeJS.ProcessEnv): Places {
  const exe = process.platform === "win32" ? ".exe" : "";
  if (packaged) {
    return {
      page: join(here, "page"),
      core: join(resourcesPath, "bin", `ailsa-desk-core${exe}`),
      resources: resourcesPath,
    };
  }
  const root = join(here, "..", "..");
  const built = ["release", "debug"].map(p => join(root, "target", p, `ailsa-desk-core${exe}`));
  return {
    page: join(root, "ui", "dist"),
    core: env["AILSA_DESK_CORE"] ?? built.find(existsSync) ?? (built[1] as string),
    resources: env["AILSA_DESK_RESOURCES"] ?? join(root, "resources"),
  };
}

/** The packaged app uses what it brought along, whatever the environment says. */
export function coreEnvironment(packaged: boolean, env: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  if (!packaged) return env;
  return Object.fromEntries(Object.entries(env).filter(([name]) => !name.startsWith("AILSA_DESK_")));
}

/**
 * Folder for the database of known compounds, 4.7 GB. On Windows the usual folder of an app wanders with the profile from
 * computer to computer, so this one lies elsewhere; on the other systems the core chooses.
 */
export function referenceFolder(platform: NodeJS.Platform, env: NodeJS.ProcessEnv): string[] {
  const local = env["LOCALAPPDATA"];
  return platform === "win32" && local ? ["--reference", join(local, "Ailsa-Desk", "reference")] : [];
}
