/** Several spectra in one picture: which belong together, and how each is told from the others without colour. */
import type { Spectrum } from "../generated/Spectrum";
import type { SpectrumData } from "./data";
import { type Axis, type Span, valueAt, whole } from "./scale";
import type { Arrangement } from "./views";

export interface Layer {
  spectrum: Spectrum;
  data: SpectrumData;
}

/** Kinds of line, distinguishable in black and white. The first one is for the spectrum the tools act on. */
export const STROKES: readonly (readonly number[])[] = [[], [7, 3], [2, 2.5], [10, 3, 2, 3]];

const signature = (s: Spectrum): string => s.axes.map(a => `${a.nucleus ?? ""} ${a.unit}`).join(" / ");

/** Spectra that share a picture; the others stand alone. The order of the first ones stays. */
export function grouped(spectra: readonly Spectrum[], arrangement: Arrangement): Spectrum[][] {
  if (arrangement === "beside") return spectra.map(s => [s]);
  const groups = new Map<string, Spectrum[]>();
  for (const s of spectra) {
    // Two maps on top of each other can still be read, three cannot; and maps cannot be stacked.
    const alone = s.axes.length === 2 && (arrangement === "stacked" || (groups.get(signature(s))?.length ?? 0) >= 2);
    const key = alone ? s.id : signature(s);
    groups.set(key, [...(groups.get(key) ?? []), s]);
  }
  return [...groups.values()];
}

/** `1H` and `1H (2)` measure the same thing. */
const plain = (label: string): string => label.replace(/ \(\d+\)$/, "");

/**
 * Names for spectra in one picture. A label is enough while every one stands for another experiment; the same experiment on two
 * samples needs what tells them apart: where it came from, else the title in the file, else its folder.
 */
export function tellingNames(
  spectra: readonly Spectrum[],
  sources: readonly { id: string; name: string }[],
): ReadonlyMap<string, string> {
  const names = new Map(spectra.map(s => [s.id, s.label]));
  for (const s of spectra) {
    const same = spectra.filter(o => plain(o.label) === plain(s.label));
    if (same.length < 2) continue;
    const ways: ((o: Spectrum) => string)[] = [
      o => sources.find(f => f.id === o.source)?.name.replace(/\.(zip|jdf|jdx|dx)$/i, "") ?? "",
      o => o.title?.split("\n")[0]?.trim() ?? "",
      o => o.path,
    ];
    const way = ways.find(name => new Set(same.map(name)).size === same.length && same.every(o => name(o) !== ""));
    if (way) names.set(s.id, `${plain(s.label)} · ${way(s)}`);
  }
  return names;
}

/** True if at least two of the spectra have the same axes. */
export const canShare = (spectra: readonly Spectrum[]): boolean => grouped(spectra, "over").length < spectra.length;

/** An axis that covers all of them, as fine as the finest. */
export function common(axes: readonly Axis[]): Axis {
  const [first] = axes as [Axis];
  if (axes.length === 1) return first;
  const spans: Span[] = axes.map(whole);
  const falling = spans[0] ? spans[0][0] > spans[0][1] : false;
  const ends = spans.flat();
  const [a, b] = falling ? [Math.max(...ends), Math.min(...ends)] : [Math.min(...ends), Math.max(...ends)];
  const step = Math.min(...axes.map(x => Math.abs(x.step))) * Math.sign(b - a);
  const size = Math.max(1, Math.round((b - a) / step));
  const axis = { ...first, step, size, first: 0 };
  return { ...axis, first: a - (valueAt(axis, -0.5) - 0) };
}
