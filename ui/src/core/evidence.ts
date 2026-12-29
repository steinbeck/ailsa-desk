/** From a statement to the measurement: showing a peak in its spectrum, and pictures of small sections. */
import { useEffect, useState } from "react";
import type { Atom } from "../generated/Atom";
import type { Entity } from "../generated/Entity";
import type { Link } from "../generated/Link";
import type { Peak } from "../generated/Peak";
import type { PictureWish } from "../generated/PictureWish";
import type { Spectrum } from "../generated/Spectrum";
import { look, show } from "../spectrum/views";
import { type Data, request } from "./client";
import { useProject } from "./project";
import { pick, pickMany } from "./selection";

type Entities = ReadonlyMap<string, Entity>;

export function entityOf<K extends Entity["type"]>(entities: Entities, id: string | null, type: K) {
  const entity = id ? entities.get(id) : undefined;
  return entity?.type === type ? (entity as Extract<Entity, { type: K }>) : null;
}

/** The peak a thing was measured by. */
export function peakOf(entities: Entities, id: string): Peak | null {
  const entity = entities.get(id);
  if (entity?.type === "peak") return entity;
  if (entity?.type === "link") return entityOf(entities, (entity as Link).peak, "peak");
  if (entity?.type === "atom") return entityOf(entities, (entity as Atom).peak, "peak");
  return null;
}

/** Section around a peak, slowest dimension first: wide enough for its neighbours. */
function around(spectrum: Spectrum, peak: Peak): [number, number][] {
  return peak.at.map((at, i) => {
    const room = spectrum.axes[i]?.nucleus === "1H" ? 0.35 : 9;
    return [at + room, at - room];
  });
}

/** Brings the spectrum of a peak onto the stage and goes there. */
export function showPeak(peak: Peak): void {
  const spectrum = entityOf(useProject.getState().entities, peak.spectrum, "spectrum");
  if (!spectrum) return;
  show(spectrum.id, false);
  const section = around(spectrum, peak);
  const [first, second] = section;
  if (second && first) look(spectrum.id, { x: second, y: first });
  else if (first) look(spectrum.id, { x: first, y: null });
  pick(peak.id);
}

/** The same for several peaks: the part of the spectrum of the first one that holds all of its peaks. */
export function showPeaks(ids: string[]): void {
  const entities = useProject.getState().entities;
  const peaks = ids.map(id => entityOf(entities, id, "peak")).filter(p => p !== null);
  const spectrum = entityOf(entities, peaks[0]?.spectrum ?? null, "spectrum");
  if (!spectrum) return;
  show(spectrum.id, false);
  const parts = peaks.filter(p => p.spectrum === spectrum.id).map(p => around(spectrum, p));
  const [first, second] = (parts[0] ?? []).map((_, axis): [number, number] => {
    const ends = parts.flatMap(part => part[axis] ?? []);
    return [Math.max(...ends), Math.min(...ends)];
  });
  if (second && first) look(spectrum.id, { x: second, y: first });
  else if (first) look(spectrum.id, { x: first, y: null });
  pickMany(ids);
}

/** A small picture of the spectrum around a peak, drawn by the core. */
export function useCrop(peak: Peak | null, width: number, height: number): string | null {
  const spectrum = useProject(s => (peak ? entityOf(s.entities, peak.spectrum, "spectrum") : null));
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    setUrl(null);
    if (!peak || !spectrum) return;
    let made: string | null = null;
    let current = true;
    const wish: Partial<PictureWish> = {
      spectrum: spectrum.id,
      region: around(spectrum, peak),
      chosen: [peak.id],
      atoms: "chosen",
      // The numbers stand beside the picture; so there is more room for the peak.
      names: "none",
      width,
      height,
      title: false,
      legend: false,
    };
    request<Data<unknown>>("picture", { wish, format: "svg" }).then(
      picture => {
        if (!current) return;
        made = URL.createObjectURL(new Blob([picture.bytes], { type: "image/svg+xml" }));
        setUrl(made);
      },
      () => {},
    );
    return () => {
      current = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [peak, spectrum, width, height]);
  return url;
}
