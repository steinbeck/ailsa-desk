/** The outcome of a search in one line that never looks more certain than it is. */
import type { LiveState } from "../generated/LiveState";
import type { Key } from "../i18n";

export type Tone = "plain" | "attention" | "alarm";

export interface Remaining {
  key: Key;
  values?: Record<string, number>;
  tone: Tone;
  more?: Key;
}

export function remaining(state: LiveState | null): Remaining {
  if (!state || state.is === "idle") return { key: "remains.idle", tone: "plain" };
  // What is missing stands below, in the words of the core.
  if (state.is === "unlike") return { key: "remains.idle", tone: "attention" };
  if (state.is === "off") return { key: "remains.off", tone: "plain", more: "remains.offText" };
  if (state.is === "by_hand") return { key: "remains.byHand", tone: "attention", more: "remains.byHandText" };
  if (state.is === "searching") return { key: "remains.searching", tone: "plain" };
  const n = state.structures;
  const s = Math.round(state.seconds);
  switch (state.outcome) {
    case "solutions":
      return n === 1
        ? { key: "remains.structures", values: { n }, tone: "plain", more: "remains.single" }
        : { key: "remains.structures", values: { n }, tone: "plain" };
    case "no_solution":
      return { key: "remains.none", tone: "alarm", more: "remains.noneText" };
    case "time_limit":
      return n > 0
        ? { key: "remains.time", values: { n, s }, tone: "attention" }
        : { key: "remains.timeNone", values: { s }, tone: "attention", more: "remains.timeNoneText" };
    // Incomplete stays incomplete, whatever number is left after the check.
    case "solution_limit":
      return n > 0
        ? { key: "remains.limit", values: { n }, tone: "attention", more: "remains.incomplete" }
        : { key: "remains.limitNone", tone: "attention", more: "remains.incomplete" };
    case "combination_limit":
      return { key: "remains.combinations", values: { n }, tone: "attention", more: "remains.incomplete" };
    case "refused":
      // A reason that has nothing to do with the entries stands below.
      if (state.message) return { key: "remains.cannot", tone: "alarm" };
      return { key: "remains.refused", tone: "alarm", more: "remains.refusedText" };
    case "not_run":
      return { key: "remains.notRun", tone: "alarm" };
    case "cancelled":
      return { key: "remains.cancelled", values: { n }, tone: "attention", more: "remains.incomplete" };
    case "failed":
      return { key: "remains.failed", tone: "alarm" };
  }
}
