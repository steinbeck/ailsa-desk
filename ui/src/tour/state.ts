/** Starting, leaving and taking up the tour again. How far it came is kept in the settings. */
import { create } from "zustand";
import { isLive, useRun } from "../core/ai";
import { request, run } from "../core/client";
import { attempt, tell } from "../core/notice";
import { setPreferences, usePreferences } from "../core/preferences";
import { useProject } from "../core/project";
import { goTo } from "../core/stage";
import type { Entity } from "../generated/Entity";
import type { Known } from "../generated/Known";
import { tr } from "../i18n";
import { texts } from "../i18n/texts";
import { STEPS } from "./steps";

/** Left for now; the strip is gone until somebody asks for it. */
export const useTour = create<{ away: boolean }>(() => ({ away: false }));

const { en, de } = texts["tour.projectTitle"];
const isTour = (title: string) => title === en || title === de;

/** The step at which the tour is, or null while it is not on the screen. An AI at work has the word; the tour waits for it. */
export function useTouring(): string | null {
  const step = usePreferences(s => s.tour.step);
  const away = useTour(s => s.away);
  const run = useRun();
  const here = useProject(s => s.status === "open" && isTourProject(s.entities));
  return step && here && !away && !(run && isLive(run)) ? step : null;
}

/** The open project is the one of the tour. */
export const inTourProject = (): boolean => isTourProject(useProject.getState().entities);

function isTourProject(entities: ReadonlyMap<string, Entity>): boolean {
  const project = entities.get("project");
  return project?.type === "project" && isTour(project.title);
}

export function toStep(name: string): void {
  void setPreferences({ tour: { step: name } });
}

/** Opens the example afresh and begins with the first step. */
export async function beginTour(): Promise<void> {
  if ((await attempt(request("project.new"))) === null) return;
  if ((await attempt(request("example.open"))) === null) return;
  await attempt(run("project.set", { title: tr("tour.projectTitle") }));
  goTo("spectra");
  useTour.setState({ away: false });
  toStep(STEPS[0]?.name ?? "");
}

/** Goes on where the tour was left: in the open project, in the one kept from last time, or from the beginning. */
export async function resumeTour(): Promise<void> {
  if (!usePreferences.getState().tour.step) return beginTour();
  useTour.setState({ away: false });
  if (useProject.getState().status === "open" && inTourProject()) return;
  const known = await attempt(request<{ recent: Known[]; unsaved: Known[] }>("projects"));
  const kept = known?.unsaved.find(p => isTour(p.title));
  const named = known?.recent.find(p => isTour(p.title) && p.exists);
  if (kept) await attempt(request("project.resume", { path: kept.path }));
  else if (named) await attempt(request("project.open", { path: named.path }));
  else await beginTour();
}

export function leaveTour(): void {
  useTour.setState({ away: true });
  tell(tr("tour.left"));
}

export function finishTour(): void {
  void setPreferences({ tour: { step: null, finished: true } });
}
