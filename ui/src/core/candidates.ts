/** The candidates of the search that follows every change, fetched when the numbers have settled. */
import { useEffect } from "react";
import { create } from "zustand";
import type { CandidateList } from "../generated/CandidateList";
import { said } from "../i18n";
import { Refused, request } from "./client";
import { useProject } from "./project";
import { useShown } from "./shown";

interface CandidatesState {
  /** Problem the list belongs to. */
  problem: string | null;
  list: CandidateList | null;
  loading: boolean;
  failure: string | null;
  /** Candidates put side by side, by name. */
  chosen: readonly string[];
}

export const useCandidates = create<CandidatesState>(() => ({
  problem: null,
  list: null,
  loading: false,
  failure: null,
  chosen: [],
}));

/** What names one structure, here and for the core. An InChIKey is not enough: tautomers can share it. */
export const nameOf = (c: { key: string; smiles: string }): string => `${c.key} ${c.smiles}`;

/** Powers of ten by which the shifts, taken together, fit worse than with the first; what the order follows. */
export const behind = (c: { support: number | null }): string | null =>
  c.support === null || c.support === 0 ? null : (-c.support / Math.LN10).toFixed(1);

export function choose(name: string): void {
  useCandidates.setState(s => ({
    chosen: s.chosen.includes(name) ? s.chosen.filter(n => n !== name) : [...s.chosen, name].slice(-3),
  }));
}

/** Keeps the list in step with the project. Used once, in the frame. */
export function useFollowCandidates(): void {
  const searching = useProject(s => s.live?.state.is === "searching");
  const entities = useProject(s => s.entities);
  const shown = useShown();
  // Shifts and solvent change the ranking without changing the search.
  const done = shown !== null && shown.structures > 0;
  const problem = shown?.problem ?? null;
  const run = shown?.run ?? null;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `entities` stands for shifts and solvent
  useEffect(() => {
    if (!done || !problem) {
      // A search that ends without a structure leaves none on the screen; while it runs the old ones stay for a moment.
      if (!searching) useCandidates.setState({ list: null, problem: null, loading: false });
      return;
    }
    let current = true;
    useCandidates.setState({ loading: true });
    request<CandidateList>("candidates", { most: 24, run }).then(
      list => {
        if (!current) return;
        useCandidates.setState(s => ({
          list,
          problem,
          loading: false,
          failure: null,
          chosen: s.chosen.filter(name => list.items.some(c => nameOf(c) === name)),
        }));
      },
      error => {
        if (!current) return;
        const failure = error instanceof Refused ? said(error.text) : String(error);
        useCandidates.setState({ list: null, problem: null, loading: false, failure });
      },
    );
    return () => {
      current = false;
    };
  }, [done, searching, problem, run, entities]);
}
