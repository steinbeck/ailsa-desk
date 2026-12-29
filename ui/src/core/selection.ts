/** One selection for the whole window: peaks, atoms and links are three sides of the same thing. */
import { create } from "zustand";
import type { Entity } from "../generated/Entity";
import { useProject } from "./project";

interface SelectionState {
  /** What was picked. */
  picked: ReadonlySet<string>;
  /** What the pointer rests on; shown more lightly and never acted upon. */
  hovered: string | null;
}

export const useSelection = create<SelectionState>(() => ({ picked: new Set(), hovered: null }));

export function pick(id: string, mode: "only" | "toggle" = "only"): void {
  useSelection.setState(s => {
    if (mode === "only") return { picked: new Set([id]) };
    const picked = new Set(s.picked);
    if (!picked.delete(id)) picked.add(id);
    return { picked };
  });
}

export function pickMany(ids: Iterable<string>): void {
  useSelection.setState({ picked: new Set(ids) });
}

export function pickNothing(): void {
  useSelection.setState({ picked: new Set(), hovered: null });
}

export function hover(id: string | null): void {
  if (useSelection.getState().hovered !== id) useSelection.setState({ hovered: id });
}

/**
 * Everything that means the same as the given things: a correlation stands for its cross-peak and its atoms, an atom for its
 * signal and its integrals, so that one choice is to be seen in every spectrum.
 */
export function related(ids: Iterable<string>, entities: ReadonlyMap<string, Entity>): Set<string> {
  const all = new Set<string>(ids);
  for (const id of [...all]) {
    const entity = entities.get(id);
    if (entity?.type === "link") {
      for (const other of [...entity.a, ...entity.b, ...(entity.peak ? [entity.peak] : [])]) all.add(other);
    } else if (entity?.type === "range") {
      for (const atom of entity.atoms) all.add(atom);
    } else if (entity?.type === "bond") {
      all.add(entity.a).add(entity.b);
    } else if (entity?.type === "peak") {
      for (const other of entities.values()) {
        if (other.type === "atom" && other.peak === id) all.add(other.id);
        if (other.type === "link" && other.peak === id) {
          all.add(other.id);
          for (const atom of [...other.a, ...other.b]) all.add(atom);
        }
      }
    }
  }
  // Their atoms are known now; each brings its own signal and the integrals of its protons.
  let atoms = false;
  for (const id of [...all]) {
    const entity = entities.get(id);
    if (entity?.type !== "atom") continue;
    atoms = true;
    if (entity.peak) all.add(entity.peak);
  }
  if (atoms) {
    for (const other of entities.values()) {
      if (other.type === "range" && other.atoms.some(a => all.has(a))) all.add(other.id);
    }
  }
  return all;
}

let lastHover: { hovered: string; entities: ReadonlyMap<string, Entity>; all: ReadonlySet<string> } | null = null;
let last: { picked: ReadonlySet<string>; entities: ReadonlyMap<string, Entity>; all: ReadonlySet<string> } | null =
  null;

/** The picked things together with all they stand for. */
export function useLit(): ReadonlySet<string> {
  const picked = useSelection(s => s.picked);
  const entities = useProject(s => s.entities);
  if (last?.picked !== picked || last.entities !== entities) {
    last = { picked, entities, all: related(picked, entities) };
  }
  return last.all;
}

export function useHoverLit(): ReadonlySet<string> {
  const hovered = useSelection(s => s.hovered);
  const entities = useProject(s => s.entities);
  if (!hovered) return empty;
  if (lastHover?.hovered !== hovered || lastHover.entities !== entities) {
    lastHover = { hovered, entities, all: related([hovered], entities) };
  }
  return lastHover.all;
}

const empty: ReadonlySet<string> = new Set();
