/**
 * Numbers of bonds. Sulfur has two in a thioether, four in a sulfoxide, six in a sulfone, and the spectra show none of
 * it. The core knows the same table and has the last word.
 */
import type { Atom } from "../generated/Atom";
import type { Counts } from "./formula";

/** What the double bonds of a group lead to, and how many there are at least. */
interface Group {
  bonds: number;
  partners: readonly string[];
  least: number;
}

const GROUPS: Readonly<Record<string, readonly Group[]>> = {
  S: [
    { bonds: 4, partners: ["O", "N"], least: 1 },
    { bonds: 6, partners: ["O", "N"], least: 2 },
  ],
  N: [{ bonds: 5, partners: ["O"], least: 1 }],
  P: [{ bonds: 5, partners: ["O", "N", "S"], least: 1 }],
};

const USUAL: Readonly<Record<string, number>> = { S: 2, N: 3, P: 3 };

/** All numbers of bonds of an element, the usual one first; empty where there is nothing to choose. */
export function bondNumbers(element: string): number[] {
  const usual = USUAL[element];
  return usual === undefined ? [] : [usual, ...(GROUPS[element] ?? []).map(g => g.bonds)];
}

export function usualBonds(element: string): number | null {
  return USUAL[element] ?? null;
}

/** The unusual numbers of bonds a formula has the partners for. */
export function otherBonds(element: string, formula: Counts): number[] {
  const there = (g: Group) => g.partners.filter(p => p !== element).reduce((n, p) => n + (formula.get(p) ?? 0), 0);
  return (GROUPS[element] ?? []).filter(g => there(g) >= g.least).map(g => g.bonds);
}

/** The number of bonds if it is settled and not the usual one. */
export function unusualBonds(atom: Atom): number | null {
  const [only, ...more] = atom.valence?.allowed ?? [];
  return only !== undefined && more.length === 0 && only !== USUAL[atom.element] ? only : null;
}

/** Atoms nobody has said anything about although the formula leaves a choice, by element. */
export function unsaidBonds(atoms: readonly Atom[], formula: Counts): { element: string; atoms: Atom[] }[] {
  return Object.keys(GROUPS)
    .filter(element => otherBonds(element, formula).length > 0)
    .map(element => ({
      element,
      atoms: atoms.filter(a => a.element === element && a.charge === 0 && a.valence === null),
    }))
    .filter(x => x.atoms.length > 0);
}

/** `S(VI)`, `N(III/V)`: short enough for the list of atoms. */
export function roman(atom: Atom): string {
  const names = ["", "I", "II", "III", "IV", "V", "VI"];
  const list = atom.valence?.allowed ?? [];
  if (list.length === 0 || (list.length === 1 && list[0] === USUAL[atom.element])) return "";
  return `${atom.element}(${list.map(n => names[n] ?? n).join("/")})`;
}
