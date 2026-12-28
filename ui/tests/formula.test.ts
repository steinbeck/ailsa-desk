import { expect, test } from "vitest";
import { balance, mayCarry, parseFormula } from "../src/core/formula";
import type { Atom } from "../src/generated/Atom";

const atom = (label: string, element: string, ...allowed: number[]) =>
  ({ label, element, hydrogens: { allowed } }) as unknown as Atom;
const names = (atoms: Atom[]) => atoms.map(a => a.label);

test("one hydrogen missing may sit on an oxygen that was entered without", () => {
  // Acetic acid with its OH forgotten.
  const atoms = [atom("C1", "C", 0), atom("C2", "C", 3), atom("O1", "O", 0), atom("O2", "O", 0)];
  const formula = parseFormula("C2H4O2");
  if (!formula) throw new Error("no formula");
  const [least] = balance(formula, atoms).hydrogens;
  expect(least).toBe(1);
  expect(names(mayCarry(atoms, least))).toEqual(["O1", "O2"]);
});

test("nitrogen has room for two, carbon and atoms already open are left alone", () => {
  const atoms = [atom("C1", "C", 0), atom("N1", "N", 0), atom("O1", "O", 0, 1)];
  expect(names(mayCarry(atoms, 2))).toEqual(["N1"]);
});

test("nothing is offered if these atoms cannot make up for what is missing, or nothing is", () => {
  const atoms = [atom("O1", "O", 0)];
  expect(mayCarry(atoms, 2)).toEqual([]);
  expect(mayCarry(atoms, 0)).toEqual([]);
  expect(mayCarry(atoms, -1)).toEqual([]);
});
