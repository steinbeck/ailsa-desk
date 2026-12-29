/** How integrals and multiplets are written and drawn. */
import type { Multiplet } from "../generated/Multiplet";
import type { Range } from "../generated/Range";
import type { tr } from "../i18n";
import type { SpectrumData } from "./data";
import type { Place } from "./place";
import { type Axis, indexAt, toPixel, valueAt } from "./scale";

/** `3.02 H`; without a scale the areas relative to the first one, without a unit. `≈` where a line below was taken off. */
export function protonsOf(range: Range, all: readonly Range[]): string {
  const about = range.line ? "≈ " : "";
  if (range.protons !== null) return `${about}${range.protons.toFixed(2)} H`;
  const first = all.find(r => r.area > 0);
  return first ? `${about}${(range.area / first.area).toFixed(2)}` : "–";
}

/** `dd, 8.1, 2.0 Hz`; for lines at equal distances without a sure pattern `m, lines 6.8 Hz apart`. */
export function multipletName(m: Multiplet, t: typeof tr): string {
  if (m.couplings.length > 0) return `${m.pattern}, ${m.couplings.map(j => j.toFixed(1)).join(", ")} Hz`;
  return m.spacing === null ? m.pattern : `${m.pattern}, ${t("integrals.apart", { n: m.spacing.toFixed(1) })}`;
}

/** The integral a stretch would cover once more: at least half of the shorter one. The core draws the line at the same place. */
export function coveredBy(ranges: readonly Range[], a: number, b: number): Range | undefined {
  const [from, to] = [Math.max(a, b), Math.min(a, b)];
  const common = (r: Range) => Math.min(r.from, from) - Math.max(r.to, to);
  return ranges
    .filter(r => common(r) >= 0.5 * Math.min(r.from - r.to, from - to))
    .sort((r, s) => common(s) - common(r))[0];
}

/** Coupling constants as typed: `8.1, 2` or `8,1 2,0`. None if something in it is no number. */
export function readCouplings(text: string): number[] | null {
  // With decimal points every comma separates; without them a comma does so only before a space.
  const parts = (text.includes(".") ? text.split(/[\s,;]+/) : text.split(/[,;]?\s+|;/).map(p => p.replace(",", ".")))
    .map(p => p.trim())
    .filter(Boolean);
  const list = parts.map(Number);
  return list.every(j => Number.isFinite(j) && j > 0) ? list.sort((a, b) => b - a) : null;
}

/** The sum of the values from the high-ppm end, the same the core reports as the area at its end. */
export function runningArea(
  data: SpectrumData,
  { from, to, line }: Pick<Range, "from" | "to" | "line">,
  place: Place,
  scale: number,
): string {
  const axis = data.axes[0] as Axis;
  const below = (at: number) => (line ? line[0] + ((line[1] - line[0]) * (from - at)) / (from - to) : 0);
  const [p, q] = [indexAt(axis, from), indexAt(axis, to)];
  const first = Math.max(0, Math.ceil(Math.min(p, q) - 1e-9));
  const last = Math.min(axis.size - 1, Math.floor(Math.max(p, q) + 1e-9));
  const step = Math.abs(axis.step);
  const lift = place.base * 0.16;
  // One point for every half pixel is enough.
  const every = Math.max(
    1,
    Math.floor(
      (last - first) /
        Math.max(20, 2 * Math.abs(toPixel(place.x, place.width, to) - toPixel(place.x, place.width, from))),
    ),
  );
  let sum = 0;
  let path = "";
  for (let i = first; i <= last; i++) {
    sum += ((data.values[i] ?? 0) - below(valueAt(axis, i))) * step;
    if ((i - first) % every !== 0 && i !== last) continue;
    const px = toPixel(place.x, place.width, valueAt(axis, i));
    path += `${path ? "L" : "M"}${px.toFixed(1)} ${(place.base - lift - sum * scale).toFixed(1)}`;
  }
  return path;
}
