/** What people can start from several places: start screen, menu, next question, dropping files. */

import type { Saved } from "../generated/Saved";
import { tr } from "../i18n";
import { request, run } from "./client";
import { attempt, tell } from "./notice";
import { useProject } from "./project";
import { shell } from "./transport";

/** Opens files or folders; a project file as a project, everything else as spectra in the open or a new project. */
export async function openPaths(paths: readonly string[]): Promise<void> {
  const project = paths.find(p => p.toLowerCase().endsWith(".ailsadesk"));
  if (project) {
    await attempt(request("project.open", { path: project }));
    return;
  }
  if (paths.length === 0) return;
  if (useProject.getState().status !== "open" && (await attempt(request("project.new"))) === null) return;
  await attempt(run("data.import", { paths: [...paths] }));
}

/** Only the Mac has a dialog for files and folders together. Elsewhere there are two ways, and both have to be in sight. */
export const oneDialog = shell.platform === "darwin";

/** The name of the way that leads to the folder of a spectrometer. */
export const openName = () => tr(oneDialog ? "start.openFolder" : "start.openDirectory");

export async function openSpectra(): Promise<void> {
  await openPaths(await shell.pickData(oneDialog ? "either" : "folders"));
}

/** Single files: JCAMP-DX, a ZIP archive, mzML, and whatever else is no folder. */
export async function openFiles(): Promise<void> {
  await openPaths(await shell.pickData("files"));
}

export async function openProject(): Promise<void> {
  const path = await shell.pickProject();
  if (path) await attempt(request("project.open", { path }));
}

/** Saving happens by itself; whoever asks for it gets it at once, and a project without a name gets one first. */
export async function save(): Promise<void> {
  if (!useProject.getState().saved?.name) return saveAs();
  const saved = await attempt(request<Saved>("project.save"));
  if (saved && !saved.problem) tell(tr("action.saved"));
}

/** Gives the project a name, or a new one. Afterwards it is saved by itself. */
export async function saveAs(): Promise<void> {
  const { saved, entities } = useProject.getState();
  const project = entities.get("project");
  const title = project?.type === "project" ? project.title : "";
  const path = await shell.saveAs(saved?.name ?? `${title || "project"}.ailsadesk`, ["ailsadesk"]);
  if (path) await attempt(request("project.save_as", { path }));
}

/** Puts a copy of the whole project where the user wants it; work goes on in the open one. */
export async function saveCopy(): Promise<void> {
  const { saved, entities } = useProject.getState();
  const sample = entities.get("sample");
  const formula = sample?.type === "sample" ? sample.formula : null;
  const name = saved?.name ?? `${formula || "Project"}.ailsadesk`;
  const target = await shell.saveAs(name, ["ailsadesk"]);
  if (target) await attempt(request("project.save_copy", { path: target }));
}

export async function openExample(): Promise<void> {
  if ((await attempt(request("project.new"))) !== null) await attempt(request("example.open"));
}

export function onDrop(event: { preventDefault(): void; dataTransfer: DataTransfer | null }): void {
  event.preventDefault();
  void openPaths([...(event.dataTransfer?.files ?? [])].map(f => shell.pathOf(f)).filter(Boolean));
}
