/** New versions of the app: what the shell says about them, and when it is asked. */
import { create } from "zustand";
import { usePreferences } from "./preferences";
import { useStage } from "./stage";
import { shell, type UpdateState } from "./transport";

const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;

interface UpdateNow {
  state: UpdateState;
  asked: boolean;
  /** Somebody has just agreed to the search and has not heard yet what came of it. */
  waiting: boolean;
}

export const useUpdate = create<UpdateNow>(() => ({ state: { kind: "idle" }, asked: false, waiting: false }));

/** The answer to the question whether to look. Whoever says yes wants to know if it does not work, this once. */
export const answered = (yes: boolean): void => useUpdate.setState({ waiting: yes });

export const isToldOfFailure = ({ waiting, state }: UpdateNow): boolean => waiting && state.kind === "failed";

/** `asked`: somebody wants to know. Then "nothing new" and "no connection" are an answer; otherwise they are nobody's business. */
export function lookForUpdate(asked: boolean): void {
  useUpdate.setState({ asked });
  shell.updates?.look();
}

/** Once, at the top: listens to the shell and looks from time to time, but only if the user has agreed. */
export function followUpdates(): void {
  if (!shell.updates) return;
  let next = 0;
  shell.updates.onState(state => {
    // Only a search that failed is tried again by itself, not a package that could not be loaded.
    if (state.kind === "failed" && useUpdate.getState().state.kind === "looking") next = Date.now() + HOUR;
    useUpdate.setState({ state, ...(["current", "offered"].includes(state.kind) ? { waiting: false } : {}) });
  });
  const maybe = () => {
    if (usePreferences.getState().updates.check !== true || Date.now() < next) return;
    next = Date.now() + DAY;
    lookForUpdate(false);
  };
  usePreferences.subscribe(maybe);
  setInterval(maybe, HOUR / 6);
  maybe();
}

/** Something to do about a new version: shown in the bar and on the start screen. */
export function hasNews(state: UpdateState): boolean {
  return ["offered", "loading", "ready", "installing"].includes(state.kind);
}

export function openUpdate(): void {
  useUpdate.setState({ waiting: false });
  useStage.setState({ dialog: "update", page: null });
}
