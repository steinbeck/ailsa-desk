import { useEffect, useMemo, useState } from "react";
import type { Spectrum } from "../generated/Spectrum";
import { fetchSpectrum, type SpectrumData } from "./data";
import type { Layer } from "./layers";

/** Spectra with their numbers, as far as those have arrived. The list stays the same object until something changes. */
export function useLayers(spectra: readonly Spectrum[]): readonly Layer[] {
  const [data, setData] = useState<ReadonlyMap<Spectrum, SpectrumData>>(new Map());
  const name = spectra
    .map(s => `${s.id} ${s.shown} ${s.reference.join()} ${JSON.stringify(s.versions[s.shown])}`)
    .join();
  // biome-ignore lint/correctness/useExhaustiveDependencies: `name` stands for everything that matters of the spectra
  const list = useMemo(() => [...spectra], [name]);
  useEffect(() => {
    let current = true;
    for (const spectrum of list) {
      fetchSpectrum(spectrum).then(
        numbers => current && setData(d => new Map(d).set(spectrum, numbers)),
        () => {},
      );
    }
    return () => {
      current = false;
    };
  }, [list]);
  return useMemo(
    () =>
      list.flatMap(spectrum => (data.has(spectrum) ? [{ spectrum, data: data.get(spectrum) as SpectrumData }] : [])),
    [list, data],
  );
}
