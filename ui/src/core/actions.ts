/** What people can start from several places: start screen, menu, next question, dropping files. */

import { request, run } from "./client";
import { attempt } from "./notice";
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

export async function openSpectra(): Promise<void> {
  await openPaths(await shell.pickData(true));
}

export async function openProject(): Promise<void> {
  const path = await shell.pickProject();
  if (path) await attempt(request("project.open", { path }));
}

async function askForPlace(): Promise<string | null> {
  const { saved, entities } = useProject.getState();
  const project = entities.get("project");
  const title = project?.type === "project" ? project.title : "";
  return shell.saveAs(saved?.name ?? `${title || "project"}.ailsadesk`, ["ailsadesk"]);
}

/** Gives the project a name, or a new one. Afterwards it is saved by itself. */
export async function saveAs(): Promise<void> {
  const path = await askForPlace();
  if (path) await attempt(request("project.save_as", { path }));
}

/** Puts a copy of the whole project somewhere, to pass it on; work goes on in the open one. */
export async function saveCopy(): Promise<void> {
  const path = await askForPlace();
  if (path) await attempt(request("project.save_copy", { path }));
}

export async function openExample(): Promise<void> {
  if ((await attempt(request("project.new"))) !== null) await attempt(request("example.open"));
}

export function onDrop(event: { preventDefault(): void; dataTransfer: DataTransfer | null }): void {
  event.preventDefault();
  void openPaths([...(event.dataTransfer?.files ?? [])].map(f => shell.pathOf(f)).filter(Boolean));
}
