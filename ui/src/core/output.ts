/** Saving what the app can write: asks for a name, then lets the core write the file. */
import type { Cleaned } from "../generated/Cleaned";
import type { Export } from "../generated/Export";
import { said, tr } from "../i18n";
import { request } from "./client";
import { attempt } from "./notice";
import { useProject } from "./project";
import { shell } from "./transport";

const fileName = (path: string): string => path.split(/[\\/]/).at(-1) ?? path;
const allowed = (name: string): string => name.replace(/[\\/:*?"<>|]/g, "-");

/** Returns the name of the file, or null if it was not saved. */
export async function saveExport(what: Export, name: string, endings: string[]): Promise<string | null> {
  const project = useProject.getState().entities.get("project");
  const title = project?.type === "project" ? project.title.trim() : "";
  const suggested = allowed(`${title ? `${title} ` : ""}${name}.${endings[0]}`);
  const path = await shell.saveAs(suggested, endings);
  if (!path) return null;
  if ((await attempt(request("export", { path, export: what }).then(() => true))) === null) return null;
  return fileName(path);
}

/** The project without AI transcripts and names from the files. Returns what to tell the user, or null. */
export async function saveClean(name: string): Promise<string | null> {
  // The title of the project often names the compound, so it is not suggested here.
  const path = await shell.saveAs(`${name}.ailsadesk`, ["ailsadesk"]);
  if (!path) return null;
  const cleaned = await attempt(request<Cleaned>("project.save_clean", { path }));
  return cleaned && [savedText(fileName(path)), ...cleaned.remaining.map(said)].join(" ");
}

export const savedText = (name: string): string => tr("export.saved", { name });
