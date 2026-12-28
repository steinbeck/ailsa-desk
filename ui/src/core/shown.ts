/**
 * The result on show: that of the search that follows every change or, as long as the LSD input is written by hand, that of
 * the last search with this text.
 */
import type { EngineRun } from "../generated/EngineRun";
import { allOf, useProject } from "./project";

export interface Shown {
  /** Fingerprint of what was searched. */
  problem: string;
  /** None for the search that follows. */
  run: string | null;
  structures: number;
}

/** The last finished search with the text that is in place now. */
export function useRunByHand(): EngineRun | null {
  return useProject(s =>
    s.live?.state.is === "by_hand"
      ? (allOf(s.entities, "run").findLast(r => r.problem === s.live?.problem && r.state === "done") ?? null)
      : null,
  );
}

export function useShown(): Shown | null {
  const live = useProject(s => s.live);
  const byHand = useRunByHand();
  if (byHand) return { problem: byHand.problem, run: byHand.id, structures: byHand.structures };
  if (live?.state.is !== "done") return null;
  return { problem: live.problem, run: null, structures: live.state.structures };
}
