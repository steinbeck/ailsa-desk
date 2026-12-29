/** The structure a record brought along, and what the entries say about it. It is no result: nobody has searched for it. */
import { useEffect } from "react";
import { create } from "zustand";
import type { FromFile } from "../generated/FromFile";
import type { Idea } from "../generated/Idea";
import { said } from "../i18n";
import { asStructure, fromCandidate } from "../molecule/edits";
import { Refused, request } from "./client";
import { useAll, useProject } from "./project";

interface State {
  file: FromFile | null;
  /** Whether it is among the candidates; none while this is being worked out. */
  idea: Idea | null;
  /** Why it cannot be shown. */
  failure: string | null;
}

const nothing: State = { file: null, idea: null, failure: null };
export const useFromFile = create<State>(() => nothing);

let round = 0;

async function ask(): Promise<void> {
  const mine = ++round;
  const current = () => mine === round;
  try {
    const file = await request<FromFile | null>("record.structure");
    if (!current()) return;
    useFromFile.setState({ file, failure: null });
    if (!file) return;
    const mol = asStructure(fromCandidate(file.structure));
    const idea = await request<Idea>("idea", { mol }).catch(() => null);
    if (current()) useFromFile.setState({ idea });
  } catch (error) {
    if (current())
      useFromFile.setState({ ...nothing, failure: error instanceof Refused ? said(error.text) : String(error) });
  }
}

/** Asks again after every step and every result, so that the answer never belongs to earlier entries. Used once, in the frame. */
export function useFollowFile(): void {
  const opened = useProject(s => s.opened);
  const step = useProject(s => s.steps.length);
  const live = useProject(s => s.live);
  const past = useProject(s => s.past !== null);
  const brought = useAll("fragment").some(f => f.origin.from === "imported");
  // biome-ignore lint/correctness/useExhaustiveDependencies: another project has another file
  useEffect(() => {
    round++;
    useFromFile.setState(nothing);
  }, [opened, brought]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: these are what the answer rests on
  useEffect(() => {
    if (brought && !past) void ask();
  }, [opened, brought, step, live, past]);
}
