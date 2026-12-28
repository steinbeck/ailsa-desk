/**
 * Looking back: the window shows the project as it was after an earlier step. Nothing can be changed there, and what goes on
 * in the meantime is kept for the return.
 */
import { create } from "zustand";
import type { Entity } from "../generated/Entity";
import type { Step } from "../generated/Step";
import { texts } from "../i18n/texts";
import { clearBench } from "../spectrum/bench";
import { setTool, show, useViews } from "../spectrum/views";
import { holdChanges, onEvent, request } from "./client";
import { latest } from "./latest";
import { complain, dismiss } from "./notice";
import { useProject } from "./project";
import { pickMany, pickNothing } from "./selection";
import { goTo } from "./stage";

let follow = true;
export const followSteps = (on: boolean) => {
  follow = on;
};

/** Turns the window to where the step happened. */
function turnTo(step: Step, entities: ReadonlyMap<string, Entity>): void {
  const area = step.command.split(".")[0] ?? "";
  if (area === "links") goTo("links");
  if (!["data", "spectrum", "peaks", "ranges", "signals"].includes(area)) return;
  goTo("spectra");
  for (const id of step.about) {
    const entity = entities.get(id);
    const spectrum = entity?.type === "spectrum" ? entity.id : entity && "spectrum" in entity ? entity.spectrum : null;
    if (!spectrum) continue;
    if (!useViews.getState().shown.includes(spectrum)) show(spectrum, false);
    return;
  }
}

/** The step asked for last while its state is on the way, so that quick steps add up. */
export const useSeeking = create<{ to: number | null }>(() => ({ to: null }));

const fetchState = latest(
  (step: number) => request<Entity[]>("journal.state", { after: step }),
  (list, step) => {
    if (useSeeking.getState().to === step) useSeeking.setState({ to: null });
    const entities = new Map(list.map(e => [e.id, e]));
    if (useProject.getState().past === null) {
      clearBench();
      setTool("zoom");
      dismiss();
      holdChanges(texts["past.fixed"]);
    }
    useProject.setState(s => ({
      past: step,
      present: s.present ?? { entities: s.entities, undo: s.undo, redo: s.redo, live: s.live },
      entities,
      undo: null,
      redo: null,
      live: null,
    }));
    const about = useProject.getState().steps.find(s => s.step === step);
    pickMany(about?.about ?? []);
    if (about && follow) turnTo(about, entities);
  },
  error => {
    useSeeking.setState({ to: null });
    complain(String(error));
  },
);

/** Shows the project as it was after a step; 0 is the empty project before the first. */
export function lookBack(step: number): void {
  const last = useProject.getState().steps.at(-1)?.step ?? 0;
  if (last === 0) return;
  const to = Math.min(Math.max(step, 0), last);
  useSeeking.setState({ to });
  fetchState(to);
}

export function toPresent(): void {
  fetchState.drop();
  useSeeking.setState({ to: null });
  holdChanges(null);
  const { present } = useProject.getState();
  if (!present) return;
  useProject.setState({ ...present, past: null, present: null });
  pickNothing();
}

/** For requests about something that may have been different then. */
export function asOf(): { after?: number } {
  const { past } = useProject.getState();
  return past === null ? {} : { after: past };
}

onEvent(event => {
  // Another project has no such past.
  if (event.event === "project_changed") toPresent();
});
