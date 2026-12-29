/** Numbers of a spectrum, fetched once per version and kept while they are of use. */
import { useEffect, useState } from "react";
import { type Data, request } from "../core/client";
import { allOf, asOf, useProject } from "../core/project";
import type { Id } from "../generated/Id";
import type { Spectrum } from "../generated/Spectrum";
import type { Matrix } from "./contours";
import type { Axis } from "./scale";

export interface SpectrumHead {
  spectrum: string;
  axes: (Axis & { time: boolean; mhz: number | null })[];
  levels: [number, number][];
  noise: number;
  offset: number;
  low: number;
  high: number;
  /** Positions of the points where they do not lie at equal distances. */
  x: number[] | null;
  sticks: boolean;
  down: boolean;
  /** Only for an edited HSQC. */
  ch_up?: boolean | null;
}

export interface SpectrumData {
  id: string;
  /** Slowest dimension first. */
  axes: SpectrumHead["axes"];
  values: Float32Array;
  matrix: Matrix | null;
  /** Standard deviation of the noise and its middle. */
  noise: number;
  offset: number;
  low: number;
  high: number;
  /** Positions of the points where they do not lie at equal distances, as in mass spectra. */
  x: Float64Array | null;
  /** Each point is a peak of its own, not part of a curve. */
  sticks: boolean;
  /** Signals point down, as in a transmission spectrum. */
  down: boolean;
  /** In an edited HSQC: whether CH and CH3 are the positive ones; null if that is not clear. */
  chUp: boolean | null;
}

export function unpack({ head, bytes }: Data<SpectrumHead>): SpectrumData {
  const values = new Float32Array(bytes);
  const [width, height] = head.levels[0] ?? [0, 0];
  const x = head.x && head.x.length > 1 ? Float64Array.from(head.x) : null;
  // For everything that only needs the ends of the axis the points may lie evenly.
  const even = (axis: SpectrumHead["axes"][number]) =>
    x ? { ...axis, first: x[0] ?? 0, step: ((x.at(-1) ?? 0) - (x[0] ?? 0)) / (x.length - 1) } : axis;
  return {
    id: head.spectrum,
    axes: head.axes.map(even),
    x,
    sticks: head.sticks,
    down: head.down,
    chUp: head.ch_up ?? null,
    values: head.levels.length ? values.subarray(0, width * height) : values,
    matrix: head.levels.length ? { width, height, levels: head.levels, values } : null,
    noise: head.noise,
    offset: head.offset,
    low: head.low,
    high: head.high,
  };
}

const kept = new Map<string, Promise<SpectrumData>>();

/** What makes the numbers of a spectrum different from the ones fetched before. */
function versionOf(s: Spectrum): string {
  return `${s.id} ${s.source} ${s.shown} ${JSON.stringify(s.versions[s.shown] ?? null)} ${s.reference.join()}`;
}

export function fetchSpectrum(spectrum: Spectrum): Promise<SpectrumData> {
  const name = `${useProject.getState().opened} ${versionOf(spectrum)}`;
  let data = kept.get(name);
  if (!data) {
    data = request<Data<SpectrumHead>>("spectrum.data", { spectrum: spectrum.id, ...asOf() }).then(unpack);
    data.catch(() => kept.delete(name));
    kept.set(name, data);
    if (kept.size > 16) kept.delete(kept.keys().next().value as string);
  }
  return data;
}

/**
 * Fetches spectra nobody asked for yet, one after the other while nothing else is to do, so that a first look does not wait
 * for the core to transform the raw data. Not more than fit into the memory of this module beside the ones on the screen.
 */
export function fetchAhead(spectra: readonly Id[]): () => void {
  let wanted = true;
  const idle = () => new Promise<void>(go => requestIdleCallback(() => go(), { timeout: 1000 }));
  void (async () => {
    for (const id of spectra.slice(0, 10)) {
      await idle();
      if (!wanted) return;
      // As it is now, not as it was when the list was made: numbers kept under an older version would come back with undo.
      const spectrum = allOf(useProject.getState().entities, "spectrum").find(s => s.id === id);
      // Whoever opens it sees the reason if it fails.
      if (spectrum) await fetchSpectrum(spectrum).catch(() => {});
    }
  })();
  return () => {
    wanted = false;
  };
}

export function useSpectrumData(spectrum: Spectrum | null): { data: SpectrumData | null; failure: unknown } {
  const [state, setState] = useState<{ name: string; data: SpectrumData | null; failure: unknown }>({
    name: "",
    data: null,
    failure: null,
  });
  const name = spectrum ? versionOf(spectrum) : "";
  // Files that were lost come back when the original is taken in again.
  const sources = useProject(s => allOf(s.entities, "source").length);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `name` stands for everything that matters of the spectrum
  useEffect(() => {
    if (!spectrum) return;
    let current = true;
    fetchSpectrum(spectrum).then(
      data => current && setState({ name, data, failure: null }),
      failure => current && setState({ name, data: null, failure }),
    );
    return () => {
      current = false;
    };
  }, [name, sources]);
  // While a new version is on its way the old picture stays, so that nothing flickers.
  return spectrum && state.data?.id === spectrum.id
    ? state
    : { data: null, failure: state.name === name ? state.failure : null };
}
