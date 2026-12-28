/** Saving what the app can write: asks for a name, then lets the core write the file. */
import type { Export } from "../generated/Export";
import { tr } from "../i18n";
import { request } from "./client";
import { attempt } from "./notice";
import { useProject } from "./project";
import { shell } from "./transport";

/** Returns the name of the file, or null if it was not saved. */
export async function saveExport(what: Export, name: string, endings: string[]): Promise<string | null> {
  const project = useProject.getState().entities.get("project");
  const title = project?.type === "project" ? project.title.trim() : "";
  const suggested = `${title ? `${title} ` : ""}${name}.${endings[0]}`.replace(/[\\/:*?"<>|]/g, "-");
  const path = await shell.saveAs(suggested, endings);
  if (!path) return null;
  if ((await attempt(request("export", { path, export: what }).then(() => true))) === null) return null;
  return path.split(/[\\/]/).at(-1) ?? path;
}

export const savedText = (name: string): string => tr("export.saved", { name });
