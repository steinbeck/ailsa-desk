/** What a measurement can really tell apart, and which signals lie closer than that. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { asOf } from "../core/past";
import { useProject } from "../core/project";
import type { Atom } from "../generated/Atom";
import type { Resolved } from "../generated/Resolved";
import type { Spectrum } from "../generated/Spectrum";

const known = new Map<string, Promise<Resolved[] | null>>();

/** One entry for each dimension, slowest first; null while unknown or if there are no raw data to tell it by. */
export function useResolution(spectrum: Spectrum): readonly Resolved[] | null {
  const [found, setFound] = useState<{ name: string; list: Resolved[] | null }>({ name: "", list: null });
  const opened = useProject(s => s.opened);
  const name = `${opened} ${spectrum.source} ${spectrum.path} ${spectrum.shown} ${spectrum.axes.map(a => a.size).join()}`;
  const { id } = spectrum;
  useEffect(() => {
    let current = true;
    let asked = known.get(name);
    if (!asked) {
      asked = request<Resolved[] | null>("spectrum.resolution", { spectrum: id, ...asOf() });
      asked.catch(() => known.delete(name));
      known.set(name, asked);
    }
    asked.then(
      list => current && setFound({ name, list }),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [name, id]);
  return found.name === name ? found.list : null;
}

export interface Close {
  /** From high to low shift. */
  atoms: readonly [Atom, Atom];
  by: number;
}

/** Neighbouring atoms whose signals cannot be told apart along an axis with this resolution. */
export function tooClose(atoms: readonly Atom[], nucleus: string | null, resolution: number): Close[] {
  const element = nucleus?.replace(/^\d+/, "");
  const list = atoms
    .filter(a => a.element === element && a.shift !== null)
    .sort((a, b) => (b.shift ?? 0) - (a.shift ?? 0));
  const close: Close[] = [];
  for (let i = 1; i < list.length; i++) {
    const [a, b] = [list[i - 1] as Atom, list[i] as Atom];
    const by = (a.shift ?? 0) - (b.shift ?? 0);
    // Equivalent atoms share one signal on purpose.
    if (by > 0 && by < resolution) close.push({ atoms: [a, b], by });
  }
  return close;
}
