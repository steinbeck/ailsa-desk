import { expect, test } from "vitest";
import { otherBonds, unsaidBonds } from "../src/core/bonds";
import { balance, doubleBonds, hasCharge, mayCarry, parseFormula, prettyIon, withCharge } from "../src/core/formula";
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

test("the charge of an ion is read and written behind its formula", () => {
  expect(["C5H14NO+", "C4H4O4 2-", "C2H3O2−", "C₅H₁₄NO⁺"].map(hasCharge)).toEqual([true, true, true, true]);
  expect(["C14H18O2", "C5H14NO", ""].map(hasCharge)).toEqual([false, false, false]);
  expect([withCharge("C5H14NO", 1), withCharge("C4H4O4", -2), withCharge("C2H6O", 0)]).toEqual([
    "C5H14NO+",
    "C4H4O4 2-",
    "C2H6O",
  ]);
  expect([prettyIon("C5H14NO", 1), prettyIon("C4H4O4", -2)]).toEqual(["C₅H₁₄NO⁺", "C₄H₄O₄²⁻"]);
});

const shaped = (element: string, hybrid: string[], valence: number[] | null = null) =>
  ({
    element,
    hybrid: { allowed: hybrid },
    valence: valence && { allowed: valence },
    charge: 0,
  }) as unknown as Atom;
const doubles = (formula: string, atoms: Atom[], charge = 0) => {
  const counts = parseFormula(formula);
  if (!counts) throw new Error("no formula");
  return doubleBonds(counts, charge, atoms);
};
const times = (n: number, atom: Atom) => Array.from({ length: n }, () => atom);

const none = { n: 0, at: [] };

test("double bonds of the atoms against the formula", () => {
  // Cyclohexanone: one double bond, one ring.
  const ketone = [...times(5, shaped("C", ["sp3"])), shaped("C", ["sp2"]), shaped("O", ["sp2"])];
  expect(doubles("C6H10O", ketone)).toEqual({ least: 1, most: 1, room: 2, beyond: none });
  // Acetonitrile: a triple bond counts two.
  expect(doubles("C2H3N", [shaped("C", ["sp3"]), shaped("C", ["sp"]), shaped("N", ["sp"])])).toEqual({
    least: 2,
    most: 2,
    room: 2,
    beyond: none,
  });
  // An open hybridisation leaves a range, a lonely sp2 atom half a bond.
  expect(doubles("C2H6O", [...times(2, shaped("C", ["sp3"])), shaped("O", ["sp3", "sp2"])])).toEqual({
    least: 0,
    most: 0.5,
    room: 0,
    beyond: none,
  });
});

test("the double bonds of sulfones and nitro groups have room of their own", () => {
  const oxygens = times(2, shaped("O", ["sp2"]));
  const sulfone = [...times(2, shaped("C", ["sp3"])), shaped("S", ["sp"], [6]), ...oxygens];
  expect(doubles("C2H6O2S", sulfone)).toEqual({
    least: 2,
    most: 2,
    room: 2,
    beyond: { n: 2, at: ["S"] },
  });
  // As long as nobody has decided between thioether and sulfone, there is no such number.
  const open = [...times(2, shaped("C", ["sp3"])), shaped("S", ["sp3"], [2, 6]), ...oxygens];
  expect(doubles("C2H6O2S", open).beyond).toBeNull();
  // Nitrobenzene, N with both double bonds to O or one of them in resonance.
  const nitro = [...times(6, shaped("C", ["sp2"])), shaped("N", ["sp2"], [5]), ...oxygens];
  const { least, most, room } = doubles("C6H5NO2", nitro);
  expect([least <= 5, most >= 5, room]).toEqual([true, true, 6]);
});

test("the formula decides which numbers of bonds are worth asking for", () => {
  const of = (element: string, formula: string) => otherBonds(element, parseFormula(formula) ?? new Map());
  expect([of("S", "C4H8S"), of("S", "C4H8OS"), of("S", "C4H8O2S"), of("S", "C4H9NOS")]).toEqual([
    [],
    [4],
    [4, 6],
    [4, 6],
  ]);
  expect([of("N", "C5H5N"), of("N", "C6H5NO2"), of("P", "C18H15P"), of("P", "C6H15O4P")]).toEqual([[], [5], [], [5]]);
  expect([of("O", "C6H5NO2"), of("C", "C6H5NO2")]).toEqual([[], []]);
});

test("only atoms nobody has said anything about are asked for", () => {
  const formula = parseFormula("C2H6O2S2") ?? new Map();
  const [said, unsaid] = [shaped("S", ["sp3"], [2]), shaped("S", ["sp3"])];
  expect(unsaidBonds([said, unsaid], formula)).toEqual([{ element: "S", atoms: [unsaid] }]);
  expect(unsaidBonds([said, { ...unsaid, charge: 1 }], formula)).toEqual([]);
});
