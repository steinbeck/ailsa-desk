/** The searches made on purpose, with what changed between them. Worked out by the core from the record. */
import { useEffect } from "react";
import { create } from "zustand";
import { request } from "../core/client";
import { useProject } from "../core/project";
import type { Round } from "../generated/Round";

export const useRounds = create<{ list: readonly Round[] }>(() => ({ list: [] }));

/** Keeps the list up to date while it is on the screen. */
export function useFollowRounds(): void {
  const opened = useProject(s => s.opened);
  const step = useProject(s => s.steps.length);
  // biome-ignore lint/correctness/useExhaustiveDependencies: every step can make a round out of date or current again
  useEffect(() => {
    let current = true;
    request<Round[]>("rounds").then(
      list => current && useRounds.setState({ list }),
      () => current && useRounds.setState({ list: [] }),
    );
    return () => {
      current = false;
    };
  }, [opened, step]);
}
