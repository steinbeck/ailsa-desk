/** The open project as the interface sees it: a copy of the core's state, kept up to date by its events. */
import { create } from "zustand";
import type { AiRun } from "../generated/AiRun";
import type { Atom } from "../generated/Atom";
import type { Bond } from "../generated/Bond";
import type { Change } from "../generated/Change";
import type { Conclusion } from "../generated/Conclusion";
import type { Consent } from "../generated/Consent";
import type { EngineRun } from "../generated/EngineRun";
import type { Entity } from "../generated/Entity";
import type { Event as CoreEvent } from "../generated/Event";
import type { Fragment } from "../generated/Fragment";
import type { Judgement } from "../generated/Judgement";
import type { Link } from "../generated/Link";
import type { Live } from "../generated/Live";
import type { NeighbourRule } from "../generated/NeighbourRule";
import type { Peak } from "../generated/Peak";
import type { Range } from "../generated/Range";
import type { Review } from "../generated/Review";
import type { Sample } from "../generated/Sample";
import type { Saved } from "../generated/Saved";
import type { SearchSettings } from "../generated/SearchSettings";
import type { Snapshot } from "../generated/Snapshot";
import type { SourceFiles } from "../generated/SourceFiles";
import type { Spectrum } from "../generated/Spectrum";
import type { Step } from "../generated/Step";
import type { Text } from "../generated/Text";
import { onClosed, onEvent, request } from "./client";
import { loadPreferences } from "./preferences";

type Kind = Entity["type"];

interface ProjectState {
  /** `none`: start screen; `lost`: the core has ended. */
  status: "connecting" | "none" | "open" | "lost";
  /** Different for each project opened. */
  opened: number;
  /** Where the user's file is and whether it holds everything done so far. */
  saved: Saved | null;
  /** What could be saved of a damaged file, until the project has a name of its own. */
  damage: Text | null;
  entities: ReadonlyMap<string, Entity>;
  steps: readonly Step[];
  undo: Text | null;
  redo: Text | null;
  live: Live | null;
  /** The earlier step the window shows, see `past.ts`; null: the present. */
  past: number | null;
  /** The present, while the window shows the past. */
  present: Pick<ProjectState, "entities" | "undo" | "redo" | "live"> | null;
  jobs: ReadonlyMap<number, Extract<CoreEvent, { event: "job" }>>;
  chemReady: boolean;
}

export const useProject = create<ProjectState>(() => ({
  status: "connecting",
  opened: 0,
  saved: null,
  damage: null,
  entities: new Map(),
  steps: [],
  undo: null,
  redo: null,
  live: null,
  past: null,
  present: null,
  jobs: new Map(),
  chemReady: false,
}));

function apply(entities: ReadonlyMap<string, Entity>, changes: readonly Change[]): ReadonlyMap<string, Entity> {
  const next = new Map(entities);
  for (const change of changes) {
    if (change.after) next.set(change.id, change.after as Entity);
    else next.delete(change.id);
  }
  return next;
}

/** Counts the projects opened, so that nothing fetched for one is taken for another. */
let opened = 0;

/** All steps; the core hands them out in portions. */
async function allSteps(): Promise<Step[]> {
  const steps: Step[] = [];
  for (;;) {
    const more = await request<Step[]>("journal", { after: steps.length, limit: 5000 });
    steps.push(...more);
    if (more.length < 5000) return steps;
  }
}

async function load(): Promise<void> {
  try {
    const [snapshot, steps] = await Promise.all([request<Snapshot>("snapshot"), allSteps()]);
    useProject.setState({
      status: "open",
      opened: ++opened,
      saved: snapshot.saved,
      damage: snapshot.damage,
      entities: new Map((snapshot.entities as Entity[]).map(e => [e.id, e])),
      steps,
      undo: snapshot.undo,
      redo: snapshot.redo,
      live: snapshot.live,
    });
  } catch {
    useProject.setState({ status: "none", entities: new Map(), steps: [], live: null, saved: null, damage: null });
  }
}

onEvent(event => {
  switch (event.event) {
    case "project_changed":
      void load();
      break;
    case "committed": {
      const { entry } = event;
      const { changes, command, ...rest } = entry;
      useProject.setState(s => {
        // An event may arrive while the first snapshot is still on its way; the snapshot then already holds it.
        const known = (s.steps.at(-1)?.step ?? 0) >= entry.step;
        const present = s.present ?? s;
        const now = {
          entities: known ? present.entities : apply(present.entities, changes),
          undo: event.undo,
          redo: event.redo,
        };
        return {
          ...(s.present ? { present: { ...s.present, ...now } } : now),
          steps: known ? s.steps : [...s.steps, { ...rest, command: command.cmd, about: changes.map(c => c.id) }],
        };
      });
      break;
    }
    case "live":
      useProject.setState(s => (s.present ? { present: { ...s.present, live: event.live } } : { live: event.live }));
      break;
    case "job":
      useProject.setState(s => {
        const jobs = new Map(s.jobs);
        if (event.state.is === "running") jobs.set(event.job, event);
        else jobs.delete(event.job);
        return { jobs };
      });
      break;
    case "saved":
      useProject.setState(s => ({ saved: event.saved, damage: event.saved.name ? null : s.damage }));
      break;
    case "chem_ready":
      useProject.setState({ chemReady: event.ready });
      break;
  }
});

onClosed(() => useProject.setState({ status: "lost" }));

export async function connect(): Promise<void> {
  const [hello] = await Promise.all([request<{ chem: boolean }>("hello"), loadPreferences()]);
  useProject.setState({ chemReady: hello.chem });
  await load();
}

interface ByKind {
  atom: Atom;
  link: Link;
  outcome: Conclusion;
  ai_run: AiRun;
  review: Review;
  consent: Consent;
  bond: Bond;
  rule: NeighbourRule;
  fragment: Fragment;
  spectrum: Spectrum;
  peak: Peak;
  range: Range;
  run: EngineRun;
  judgement: Judgement;
  source: SourceFiles;
}

const cache = new WeakMap<ReadonlyMap<string, Entity>, Map<Kind, Entity[]>>();

/** All entities of a kind, in the order of their numbers. The list stays the same object until something changes. */
export function allOf<K extends keyof ByKind>(entities: ReadonlyMap<string, Entity>, kind: K): readonly ByKind[K][] {
  let kinds = cache.get(entities);
  if (!kinds) {
    kinds = new Map();
    cache.set(entities, kinds);
  }
  let list = kinds.get(kind);
  if (!list) {
    list = [...entities.values()].filter(e => e.type === kind);
    list.sort((a, b) => Number(a.id.replace(/\D/g, "")) - Number(b.id.replace(/\D/g, "")));
    kinds.set(kind, list);
  }
  return list as unknown as ByKind[K][];
}

export function useAll<K extends keyof ByKind>(kind: K): readonly ByKind[K][] {
  return useProject(s => allOf(s.entities, kind));
}

/** For requests about something that may have been different then. */
export function asOf(): { after?: number } {
  const { past } = useProject.getState();
  return past === null ? {} : { after: past };
}

/** While the window shows the past there is nothing to enter. */
export function useIsPast(): boolean {
  return useProject(s => s.past !== null);
}

export function useSample(): Sample | null {
  return useProject(s => (s.entities.get("sample") as (Sample & { type: "sample" }) | undefined) ?? null);
}

export function useSearch(): SearchSettings | null {
  return useProject(s => (s.entities.get("search") as (SearchSettings & { type: "search" }) | undefined) ?? null);
}

/** Carbons by falling shift, then the other elements: the order used everywhere, the engine's numbering included. */
export function inOrder(atoms: readonly Atom[]): Atom[] {
  return [...atoms].sort(
    (a, b) =>
      Number(a.element !== "C") - Number(b.element !== "C") ||
      (a.element === b.element ? 0 : a.element < b.element ? -1 : 1) ||
      (b.shift ?? -1e9) - (a.shift ?? -1e9) ||
      Number(a.id.replace(/\D/g, "")) - Number(b.id.replace(/\D/g, "")),
  );
}
