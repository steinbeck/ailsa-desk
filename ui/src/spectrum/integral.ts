/** How integrals and multiplets are written. */
import type { Multiplet } from "../generated/Multiplet";
import type { Range } from "../generated/Range";

/** `3.02 H`; without a scale the areas relative to the first one, without a unit. */
export function protonsOf(range: Range, all: readonly Range[]): string {
  if (range.protons !== null) return `${range.protons.toFixed(2)} H`;
  const first = all.find(r => r.area > 0);
  return first ? (range.area / first.area).toFixed(2) : "–";
}

/** `dd, 8.1, 2.0 Hz` */
export function multipletName(m: Multiplet): string {
  return m.couplings.length > 0 ? `${m.pattern}, ${m.couplings.map(j => j.toFixed(1)).join(", ")} Hz` : m.pattern;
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
