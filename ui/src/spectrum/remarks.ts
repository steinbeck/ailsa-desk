/** What the readers say about each spectrum, in the language of the interface. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { asOf, useAll, useProject } from "../core/project";
import type { Remark } from "../generated/Remark";
import type { Spectrum } from "../generated/Spectrum";
import type { SpectrumWords } from "../generated/SpectrumWords";

const known = new Map<string, Promise<readonly SpectrumWords[]>>();

function useWords(): readonly SpectrumWords[] {
  const spectra = useAll("spectrum");
  const opened = useProject(s => s.opened);
  const [words, setWords] = useState<readonly SpectrumWords[]>([]);
  const name = JSON.stringify([opened, spectra.map(s => [s.id, s.kind_basis, s.remarks])]);
  const some = spectra.length > 0;
  useEffect(() => {
    if (!some) return;
    let current = true;
    let asked = known.get(name);
    if (!asked) {
      asked = request<SpectrumWords[]>("spectra.words", asOf());
      asked.catch(() => known.delete(name));
      known.set(name, asked);
    }
    asked.then(
      list => current && setWords(list),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [name, some]);
  return words;
}

export function useWordsOf(spectrum: Spectrum): SpectrumWords | null {
  return useWords().find(w => w.spectrum === spectrum.id) ?? null;
}

/** What makes a spectrum other than it looks: parts are missing, or an axis is uncertain. */
export function useWarnings(): ReadonlyMap<string, readonly Remark[]> {
  const list = useWords().map(w => [w.spectrum, w.remarks.filter(r => r.serious)] as const);
  return new Map(list.filter(([, remarks]) => remarks.length > 0));
}
