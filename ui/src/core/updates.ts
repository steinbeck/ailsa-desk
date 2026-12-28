/** New versions of the app: what the shell says about them, and when it is asked. */
import { create } from "zustand";
import { usePreferences } from "./preferences";
import { useStage } from "./stage";
import { shell, type UpdateState } from "./transport";

const DAY = 24 * 60 * 60 * 1000;

export const useUpdate = create<{ state: UpdateState; asked: boolean }>(() => ({
  state: { kind: "idle" },
  asked: false,
}));

/** `asked`: somebody wants to know. Then "nothing new" and "no connection" are an answer; otherwise they are nobody's business. */
export function lookForUpdate(asked: boolean): void {
  useUpdate.setState({ asked });
  shell.updates?.look();
}

/** Once, at the top: listens to the shell and looks from time to time, but only if the user has agreed. */
export function followUpdates(): void {
  if (!shell.updates) return;
  shell.updates.onState(state => useUpdate.setState({ state }));
  let last = 0;
  const maybe = () => {
    if (usePreferences.getState().updates.check !== true || Date.now() - last < DAY) return;
    last = Date.now();
    lookForUpdate(false);
  };
  usePreferences.subscribe(maybe);
  setInterval(maybe, DAY / 12);
  maybe();
}

/** Something to do about a new version: shown in the bar and on the start screen. */
export function hasNews(state: UpdateState): boolean {
  return ["offered", "loading", "ready", "installing"].includes(state.kind);
}

export const openUpdate = () => useStage.setState({ dialog: "update", page: null });
