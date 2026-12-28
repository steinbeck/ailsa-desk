/**
 * Numbers of bonds. Sulfur has two in a thioether, four in a sulfoxide, six in a sulfone, and the spectra show none of
 * it. The core knows the same table and has the last word.
 */
import type { Atom } from "../generated/Atom";
import { tr } from "../i18n";
import { run } from "./client";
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

const LEFT_OUT = { S: "bonds.outS", N: "bonds.outN", P: "bonds.outP" } as const;
const OTHERS = { S: "bonds.othersS", N: "bonds.othersN", P: "bonds.othersP" } as const;
const WORDS = {
  S2: "bonds.S2",
  S4: "bonds.S4",
  S6: "bonds.S6",
  N3: "bonds.N3",
  N5: "bonds.N5",
  P3: "bonds.P3",
  P5: "bonds.P5",
} as const;

/** `no sulfoxide, no sulfone`: what the usual number of bonds excludes. */
export function leftOut(element: string): string {
  const key = LEFT_OUT[element as keyof typeof LEFT_OUT];
  return key ? tr(key) : "";
}

/** `sulfoxide, sulfone`: what the button also allows. */
export function others(element: string): string {
  const key = OTHERS[element as keyof typeof OTHERS];
  return key ? tr(key) : "";
}

/** `6 (sulfone, sulfonamide)`. */
export function bondsInWords(element: string, bonds: number): string {
  const key = WORDS[`${element}${bonds}` as keyof typeof WORDS];
  return key ? tr(key) : String(bonds);
}

/** `S(VI)`, `N(III/V)`: short enough for the list of atoms. */
export function roman(atom: Atom): string {
  const names = ["", "I", "II", "III", "IV", "V", "VI"];
  const list = atom.valence?.allowed ?? [];
  if (list.length === 0 || (list.length === 1 && list[0] === USUAL[atom.element])) return "";
  return `${atom.element}(${list.map(n => names[n] ?? n).join("/")})`;
}

/** One of each group of equivalent atoms: what is set for it holds for the others. */
function each(atoms: readonly Atom[]): Atom[] {
  return atoms.filter((a, i) => a.equivalent === null || atoms.findIndex(b => b.equivalent === a.equivalent) === i);
}

/** Searches with the other numbers of bonds as well, one atom after the other. */
export async function openBonds(atoms: readonly Atom[], formula: Counts, why: string): Promise<void> {
  for (const a of each(atoms)) {
    const valence = [USUAL[a.element] ?? 0, ...otherBonds(a.element, formula)];
    await run("atoms.set", { atom: a.id, valence }, why);
  }
}

/** Turns an assumption into something a person has said. */
export async function settleBonds(atoms: readonly Atom[]): Promise<void> {
  for (const a of each(atoms)) await run("atoms.set", { atom: a.id, valence: [USUAL[a.element] ?? 0] });
}
