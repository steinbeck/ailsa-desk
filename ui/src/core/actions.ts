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

/** Puts a copy of the whole project where the user wants it; work goes on in the open one. */
export async function saveCopy(): Promise<void> {
  const { path, entities } = useProject.getState();
  const sample = entities.get("sample");
  const formula = sample?.type === "sample" ? sample.formula : null;
  const name = path?.split(/[\\/]/).at(-1) ?? `${formula || "Project"}.ailsadesk`;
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
