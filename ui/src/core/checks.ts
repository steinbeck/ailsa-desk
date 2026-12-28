/** What has to be said beside the present result, and what each reading of a doubtful correlation would leave. */
import { useEffect } from "react";
import { create } from "zustand";
import type { Check } from "../generated/Check";
import type { WhatIf } from "../generated/WhatIf";
import { useCandidates } from "./candidates";
import { request } from "./client";
import { useProject } from "./project";
import { useShown } from "./shown";

interface ChecksState {
  list: readonly Check[];
}

export const useChecks = create<ChecksState>(() => ({ list: [] }));

/** Keeps the list in step with the result. Used once, in the frame. */
export function useFollowChecks(): void {
  const searching = useProject(s => s.live?.state.is === "searching");
  const shown = useShown();
  const step = useProject(s => s.steps.length);
  const candidates = useCandidates(s => s.list);
  const done = shown !== null;
  const run = shown?.run ?? null;
  const waiting = done && shown.structures > 0 && !candidates;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` and `candidates` stand for everything the list rests on
  useEffect(() => {
    if (!done) {
      if (!searching) useChecks.setState({ list: [] });
      return;
    }
    if (waiting) return;
    let current = true;
    request<Check[]>("checks", { run }).then(
      list => {
        if (current) useChecks.setState({ list });
      },
      () => {
        // The result was replaced while the question was on its way; the next one brings its own list.
        if (current) useChecks.setState({ list: [] });
      },
    );
    return () => {
      current = false;
    };
  }, [done, waiting, shown?.problem, run, step, candidates]);
}

export function askWhatIf(links: readonly string[]): Promise<WhatIf[]> {
  return request<WhatIf[]>("what_if", { links });
}
