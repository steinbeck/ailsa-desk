/** From an entry to what was measured: the cross-peak of a correlation, the line of an atom. */
import { useProject } from "../core/project";
import { pick, pickMany } from "../core/selection";
import { goTo } from "../core/stage";
import type { Atom } from "../generated/Atom";
import type { Peak } from "../generated/Peak";
import { look, show, useViews } from "../spectrum/views";

/** So much is shown on either side of a signal, in ppm. */
const AROUND = { carbon: 8, proton: 0.5 };

function peakOf(id: string): Peak | null {
  const { entities } = useProject.getState();
  const entity = entities.get(id);
  const peak = entity?.type === "link" || entity?.type === "atom" ? entity.peak : id;
  const found = peak ? entities.get(peak) : undefined;
  return found?.type === "peak" ? found : null;
}

export const hasSignal = (id: string | null): boolean => id !== null && peakOf(id) !== null;

/** Picks the entry and shows the place in the spectrum it was taken from. */
export function showSignal(id: string): void {
  pick(id);
  const peak = peakOf(id);
  if (!peak) return;
  goTo("spectra");
  if (!useViews.getState().shown.includes(peak.spectrum)) show(peak.spectrum, false);
  const spectrum = useProject.getState().entities.get(peak.spectrum);
  const [first, second] = peak.at;
  if (spectrum?.type !== "spectrum" || first === undefined) return;
  const span = (at: number, by: number) => [at + by, at - by] as const;
  if (second === undefined) {
    look(peak.spectrum, { x: span(first, spectrum.kind === "proton" ? AROUND.proton : AROUND.carbon), y: null });
  } else {
    const other = spectrum.kind === "cosy" ? AROUND.proton : AROUND.carbon;
    look(peak.spectrum, { x: span(second, AROUND.proton), y: span(first, other) });
  }
}

/** Shows the place where a cross-peak between two atoms would be, whether or not there is one. */
export function showPlace(kind: "hmbc" | "cosy" | "one_bond", a: Atom, b: Atom): void {
  pickMany([a.id, b.id]);
  const spectrum = [...useProject.getState().entities.values()].find(e => e.type === "spectrum" && e.kind === kind);
  goTo("spectra");
  if (spectrum?.type !== "spectrum") return;
  if (!useViews.getState().shown.includes(spectrum.id)) show(spectrum.id, false);
  const span = (at: readonly number[], by: number) => [Math.max(...at) + by, Math.min(...at) - by] as const;
  const [across, up] = [b.proton_shifts, kind === "cosy" ? a.proton_shifts : a.shift === null ? [] : [a.shift]];
  if (across.length === 0 || up.length === 0) return;
  look(spectrum.id, {
    x: span(across, AROUND.proton),
    y: span(up, kind === "cosy" ? AROUND.proton : AROUND.carbon),
  });
}
