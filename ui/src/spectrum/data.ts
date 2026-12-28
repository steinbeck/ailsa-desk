/** Numbers of a spectrum, fetched once per version and kept while they are of use. */
import { useEffect, useState } from "react";
import { type Data, request } from "../core/client";
import { useProject } from "../core/project";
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
  x: number[] | null;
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
}

export function unpack({ head, bytes }: Data<SpectrumHead>): SpectrumData {
  const values = new Float32Array(bytes);
  const [width, height] = head.levels[0] ?? [0, 0];
  return {
    id: head.spectrum,
    axes: head.axes,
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
    data = request<Data<SpectrumHead>>("spectrum.data", { spectrum: spectrum.id }).then(unpack);
    data.catch(() => kept.delete(name));
    kept.set(name, data);
    if (kept.size > 16) kept.delete(kept.keys().next().value as string);
  }
  return data;
}

export function useSpectrumData(spectrum: Spectrum | null): { data: SpectrumData | null; failure: unknown } {
  const [state, setState] = useState<{ name: string; data: SpectrumData | null; failure: unknown }>({
    name: "",
    data: null,
    failure: null,
  });
  const name = spectrum ? versionOf(spectrum) : "";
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
  }, [name]);
  // While a new version is on its way the old picture stays, so that nothing flickers.
  return spectrum && state.data?.id === spectrum.id
    ? state
    : { data: null, failure: state.name === name ? state.failure : null };
}
