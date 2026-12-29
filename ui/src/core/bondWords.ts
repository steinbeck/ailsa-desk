/** Numbers of bonds in words, and the two answers to an assumption about them. */
import type { Atom } from "../generated/Atom";
import { tr } from "../i18n";
import { otherBonds, usualBonds } from "./bonds";
import { run } from "./client";
import type { Counts } from "./formula";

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

/** One of each group of equivalent atoms: what is set for it holds for the others. */
function each(atoms: readonly Atom[]): Atom[] {
  return atoms.filter((a, i) => a.equivalent === null || atoms.findIndex(b => b.equivalent === a.equivalent) === i);
}

/** Searches with the other numbers of bonds as well, one atom after the other. */
export async function openBonds(atoms: readonly Atom[], formula: Counts, why: string): Promise<void> {
  for (const a of each(atoms)) {
    const valence = [usualBonds(a.element) ?? 0, ...otherBonds(a.element, formula)];
    await run("atoms.set", { atom: a.id, valence }, why);
  }
}

/** Turns an assumption into something a person has said. */
export async function settleBonds(atoms: readonly Atom[]): Promise<void> {
  for (const a of each(atoms)) await run("atoms.set", { atom: a.id, valence: [usualBonds(a.element) ?? 0] });
}
