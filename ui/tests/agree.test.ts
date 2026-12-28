import { expect, test, vi } from "vitest";

vi.stubGlobal("document", { documentElement: {} });
vi.stubGlobal("navigator", { language: "en" });
const { agree } = await import("../src/i18n");

test("words go with the number before them, as in the core", () => {
  const said = (n: string) => agree(`Search finished: ${n} ⟨structure fits|structures fit⟩.`);
  expect(said("1")).toBe("Search finished: 1 structure fits.");
  for (const n of ["0", "2", "11", "21", "2\u202f001", "1.0", "1,1"])
    expect(said(n)).toBe(`Search finished: ${n} structures fit.`);
  expect(agree("1 ⟨atom|atoms⟩ and 2 ⟨correlation|correlations⟩")).toBe("1 atom and 2 correlations");
  expect(agree("3 ⟨atom|atoms⟩ and 1 ⟨correlation|correlations⟩")).toBe("3 atoms and 1 correlation");
});

test("what is no such group stays", () => {
  for (const text of ["⟨a|b⟩", "sample ⟨a|b⟩", "1 ⟨a⟩", "1 ⟨a|b", "1⟨a|b⟩", ""]) expect(agree(text)).toBe(text);
});
