/** What separates the structures on the screen and what all candidates share, asked of the core; and judging them. */
import { useEffect, useState } from "react";
import { create } from "zustand";
import { nameOf, useCandidates } from "../core/candidates";
import { request, run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll, useProject } from "../core/project";
import { rankedRun } from "../core/ranked";
import type { Candidate } from "../generated/Candidate";
import type { Compared } from "../generated/Compared";
import type { Judgement } from "../generated/Judgement";
import type { Shared } from "../generated/Shared";
import type { Verdict } from "../generated/Verdict";

/** The answer belongs to the structures it was asked for; until a new one is there, there is none. */
export function useCompared(shown: readonly Candidate[]): Compared | null {
  const [answer, setAnswer] = useState<{ of: string; compared: Compared } | null>(null);
  const entities = useProject(s => s.entities);
  const list = useCandidates(s => s.list);
  // Another assignment of the signals is another drawing of the same structure.
  const of = shown.map(c => `${nameOf(c)} ${c.bonds.map(b => `${b.a}-${b.b}`).join()}`).join("|");
  // biome-ignore lint/correctness/useExhaustiveDependencies: `of` names the structures, `entities` the correlations
  useEffect(() => {
    if (shown.length < 2) return;
    let current = true;
    request<Compared>("compare", { shown }).then(
      compared => current && setAnswer({ of, compared }),
      // Atoms changed since these were found; the next list brings its own question.
      () => current && setAnswer(null),
    );
    return () => {
      current = false;
    };
  }, [of, entities, list]);
  return answer?.of === of ? answer.compared : null;
}

export function useShared(): { shared: Shared | null; busy: boolean } {
  const [answer, setAnswer] = useState<{ shared: Shared | null; busy: boolean }>({ shared: null, busy: true });
  const list = useCandidates(s => s.list);
  const entities = useProject(s => s.entities);
  // biome-ignore lint/correctness/useExhaustiveDependencies: asked again for each list and when correlations change
  useEffect(() => {
    let current = true;
    setAnswer(a => ({ ...a, busy: true }));
    request<Shared | null>("shared").then(
      shared => current && setAnswer({ shared, busy: false }),
      () => current && setAnswer({ shared: null, busy: false }),
    );
    return () => {
      current = false;
    };
  }, [list, entities]);
  return answer;
}

export const useJudgement = (name: string): Judgement | null =>
  useAll("judgement").find(j => nameOf(j) === name) ?? null;

/** Asked for from elsewhere: the line of this candidate opens with its question for a reason. */
export const useAsking = create<{ candidate: string | null; verdict: Verdict }>(() => ({
  candidate: null,
  verdict: "favoured",
}));

/** Favours or rejects a candidate; without a verdict the judgement is taken back. */
export async function judge(name: string, verdict: Verdict | null, reason: string): Promise<boolean> {
  if (verdict) {
    const known = [...useProject.getState().entities.values()].some(
      e => e.type === "ranking" && e.best.some(c => nameOf(c) === name),
    );
    if (!known && !(await rankedRun())) return false;
  }
  return (await attempt(run("candidates.judge", { key: name, verdict, reason }))) !== null;
}
