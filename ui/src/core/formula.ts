/** Counting, as chemists do in their heads. The core checks everything again. */
import type { Atom } from "../generated/Atom";

export type Counts = Map<string, number>;

export function parseFormula(text: string): Counts | null {
  const counts: Counts = new Map();
  const clean = text.replace(/\s+/g, "");
  if (!/^([A-Z][a-z]?\d*)+$/.test(clean)) return null;
  for (const [, element, number] of clean.matchAll(/([A-Z][a-z]?)(\d*)/g)) {
    if (element) counts.set(element, (counts.get(element) ?? 0) + (number ? Number(number) : 1));
  }
  return counts;
}

const VALENCE: Record<string, number> = { H: 1, B: 3, C: 4, N: 3, O: 2, F: 1, Si: 4, P: 3, S: 2, Cl: 1, Br: 1, I: 1 };

export function doubleBondEquivalents(counts: Counts, charge = 0): number {
  let sum = 2 + charge;
  for (const [element, n] of counts) sum += ((VALENCE[element] ?? 2) - 2) * n;
  return sum / 2;
}

/** `C5H14NO+`, `C4H4O4 2-`: the way the core writes and reads the formula of an ion. */
export function withCharge(formula: string, charge: number): string {
  if (charge === 0 || !formula) return formula;
  const sign = charge < 0 ? "-" : "+";
  return Math.abs(charge) === 1 ? `${formula}${sign}` : `${formula} ${Math.abs(charge)}${sign}`;
}

/** True if a formula as typed ends with a charge. */
export function hasCharge(text: string): boolean {
  return /[+\-−–⁺⁻]\s*[\d⁰¹²³⁴⁵⁶⁷⁸⁹]*\s*$/.test(text);
}

/** `C₅H₁₄NO⁺`. */
export function prettyIon(formula: string, charge: number): string {
  if (charge === 0 || !formula) return prettyFormula(formula);
  const size = Math.abs(charge) === 1 ? "" : ("⁰¹²³⁴⁵⁶⁷⁸⁹"[Math.abs(charge)] ?? "");
  return `${prettyFormula(formula)}${size}${charge < 0 ? "⁻" : "⁺"}`;
}

/** Double bonds of the atoms against what the formula allows. */
export interface DoubleBonds {
  /** Double bonds, a triple bond counted twice; half a number if an atom has nobody to share one with. */
  least: number;
  most: number;
  /** Rings plus double bonds, with those of sulfones and nitro groups that the usual numbers of bonds do not count. */
  room: number;
  /** Those that no formula counts, and the elements they are at; `null` as long as the number of bonds is open. */
  beyond: { n: number; at: string[] } | null;
}

export function doubleBonds(counts: Counts, charge: number, atoms: readonly Atom[]): DoubleBonds {
  // For each number of bonds an atom may have: double bonds of the atom, and how many more the count has to allow.
  const ways = atoms.map(a => {
    const numbers = a.valence?.allowed ?? [];
    const usual = a.hybrid.allowed.map(h => ({ pi: h === "sp3" ? 0 : h === "sp2" ? 1 : 2, more: 0 }));
    if (numbers.length === 0) return usual;
    return numbers.flatMap(n => {
      const more = (n - (VALENCE[a.element] ?? n)) / 2;
      if (more <= 0) return usual;
      const pi = a.element === "N" ? [1, 2] : a.element === "S" ? [more] : [1];
      return pi.map(p => ({ pi: p, more }));
    });
  });
  const sum = (pick: (list: number[]) => number, of: (w: { pi: number; more: number }) => number) =>
    ways.reduce((n, list) => n + (list.length ? pick(list.map(of)) : 0), 0);
  const least = (list: number[]) => Math.min(...list);
  const most = (list: number[]) => Math.max(...list);
  return {
    least: sum(least, w => w.pi) / 2,
    most: sum(most, w => w.pi) / 2,
    room: doubleBondEquivalents(counts, charge) + sum(most, w => w.more),
    beyond:
      sum(least, w => w.more) === sum(most, w => w.more)
        ? {
            n: sum(most, w => w.more),
            at: [...new Set(atoms.filter((_, i) => ways[i]?.some(w => w.more > 0)).map(a => a.element))],
          }
        : null,
  };
}

export interface Balance {
  /** Positive: missing in the atom list; negative: too many. Hydrogens as a range if questions are open. */
  elements: [string, number][];
  hydrogens: [number, number];
}

export function balance(counts: Counts, atoms: readonly Atom[]): Balance {
  const have: Counts = new Map();
  let least = 0;
  let most = 0;
  for (const atom of atoms) {
    have.set(atom.element, (have.get(atom.element) ?? 0) + 1);
    least += Math.min(...atom.hydrogens.allowed);
    most += Math.max(...atom.hydrogens.allowed);
  }
  const elements: [string, number][] = [];
  for (const element of new Set([...counts.keys(), ...have.keys()])) {
    if (element === "H") continue;
    const difference = (counts.get(element) ?? 0) - (have.get(element) ?? 0);
    if (difference !== 0) elements.push([element, difference]);
  }
  const wanted = counts.get("H") ?? 0;
  return { elements, hydrogens: [wanted - most, wanted - least] };
}

export function hydrogensName(element: string, hydrogens: readonly number[]): string {
  return hydrogens.map(h => (h === 0 ? element : h === 1 ? `${element}H` : `${element}H${subscript(h)}`)).join(" / ");
}

export function subscript(n: number): string {
  return String(n).replace(/\d/g, d => "₀₁₂₃₄₅₆₇₈₉"[Number(d)] ?? d);
}

export function prettyFormula(text: string): string {
  return text.replace(/\d+/g, d => subscript(Number(d)));
}

/** `CH3` and `sp2` in a sentence of the core, written as people write them. */
export function pretty(sentence: string): string {
  return sentence
    .replace(/\b(CH|NH|OH)([2-4])\b/g, (_, group, n) => `${group}${subscript(Number(n))}`)
    .replace(/\bsp([23])\b/g, (_, n) => (n === "2" ? "sp²" : "sp³"));
}

/** Hydrogens on these atoms show in no carbon spectrum, so they are the first to be missed. */
export const ON_HETERO: Readonly<Record<string, readonly number[]>> = { O: [0, 1], S: [0, 1], N: [0, 1, 2] };

/**
 * Atoms entered without hydrogen that could carry the missing ones. None if they cannot make up for all of them: then
 * something else is wrong as well. Leaving open whether they carry any excludes nothing.
 */
export function mayCarry(atoms: readonly Atom[], missing: number): Atom[] {
  const closed = atoms.filter(a => a.element in ON_HETERO && Math.max(...a.hydrogens.allowed) === 0);
  const room = closed.reduce((n, a) => n + Math.max(...(ON_HETERO[a.element] ?? [0])), 0);
  return missing > 0 && missing <= room ? closed : [];
}
