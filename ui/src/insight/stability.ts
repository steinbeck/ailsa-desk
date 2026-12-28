/** Whether the first candidate stays first if correlations reach further: what is known, and the searches that find out. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { useProject } from "../core/project";
import type { Stability } from "../generated/Stability";

/** The answer for the present entries; none while nothing has been found for them. */
export function useStability(): Stability | null {
  const [answer, setAnswer] = useState<Stability | null>(null);
  const opened = useProject(s => s.opened);
  const step = useProject(s => s.steps.length);
  const live = useProject(s => s.live);
  const done = live?.state.is === "done" && live.state.structures > 0;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a search in the record, other shifts, other entries
  useEffect(() => {
    if (!done) {
      setAnswer(null);
      return;
    }
    let current = true;
    request<Stability>("stability").then(
      a => current && setAnswer(a),
      () => current && setAnswer(null),
    );
    return () => {
      current = false;
    };
  }, [opened, step, done, live?.problem]);
  return answer;
}

/** The job that makes the searches, while it is going on. */
export const useStabilityJob = () => useProject(s => [...s.jobs.values()].find(j => j.kind === "stability") ?? null);

export const findStability = () => attempt(request("stability.start"));
export const stopJob = (job: number) => attempt(request("job.cancel", { job }));
