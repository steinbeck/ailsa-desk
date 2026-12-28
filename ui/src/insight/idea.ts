/** A structure of one's own, tested against the entries. It is not part of the project: it says something about it. */
import { useEffect } from "react";
import { create } from "zustand";
import { useCandidates } from "../core/candidates";
import { Refused, request } from "../core/client";
import { useProject } from "../core/project";
import type { Idea } from "../generated/Idea";
import { said } from "../i18n";
import type { Drawn as Drawing } from "../molecule/edits";

/** SMILES or InChI as written, or a drawing as `python/PROTOCOL.md` describes it. */
export type Drawn =
  | { text: string }
  | {
      mol: {
        atoms: { id: number; element: string; h: number; charge?: number }[];
        bonds: { a: number; b: number; order: number }[];
      };
    };

interface IdeaState {
  /** What stands in the field. */
  text: string;
  /** What is drawn instead of written; none while the area is closed. */
  drawing: Drawing | null;
  asked: Drawn | null;
  idea: Idea | null;
  busy: boolean;
  failure: string | null;
  /** The entries the answer belongs to. */
  basis: string | null;
}

const nothing: IdeaState = {
  text: "",
  drawing: null,
  asked: null,
  idea: null,
  busy: false,
  failure: null,
  basis: null,
};
export const useIdea = create<IdeaState>(() => nothing);

/** Changes whenever the answer could be another one: entries, shifts, solvent, result. */
function basisNow(): string {
  const { live, steps, opened } = useProject.getState();
  const { problem, list } = useCandidates.getState();
  return [opened, steps.length, live?.problem, live?.state.is, problem, list?.total].join();
}

let round = 0;

export async function testIdea(asked: Drawn): Promise<void> {
  const mine = ++round;
  const basis = basisNow();
  useIdea.setState({ asked, busy: true, basis });
  try {
    const idea = await request<Idea>("idea", asked);
    if (mine === round) useIdea.setState({ idea, busy: false, failure: null });
  } catch (error) {
    if (mine !== round) return;
    const failure = error instanceof Refused ? said(error.text) : String(error);
    useIdea.setState({ idea: null, busy: false, failure });
  }
}

export function forgetIdea(): void {
  round++;
  useIdea.setState(nothing);
}

/** Asks again when something changed, so that the answer never belongs to earlier entries. Used once, in the frame. */
export function useFollowIdea(): void {
  const opened = useProject(s => s.opened);
  const step = useProject(s => s.steps.length);
  const live = useProject(s => s.live);
  const list = useCandidates(s => s.list);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another project, another case
  useEffect(() => forgetIdea, [opened]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: these four are what the answer rests on
  useEffect(() => {
    const { asked, basis } = useIdea.getState();
    if (asked && basis !== basisNow()) void testIdea(asked);
  }, [step, live, list]);
}
