import { expect, test } from "vitest";
import { untried } from "../src/core/blame";

const change = [{ id: "a11", text: { en: "C11: CH instead of CH2", de: "C11: CH statt CH2" } }];

test("that not everything was tried is said whatever was found", () => {
  const said = (atoms: (typeof change)[], all_atoms: boolean) => untried({ fits: false, atoms, all_atoms });
  expect(said([], false)).toBe("doubts.blameSomeAtoms");
  expect(said([change], false)).toBe("doubts.blameMoreAtoms");
  expect(said([], true)).toBe("doubts.blameNoAtoms");
  expect(said([change], true)).toBeNull();
  expect(untried({ fits: true, atoms: [], all_atoms: false })).toBeNull();
});
