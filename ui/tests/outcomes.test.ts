import { describe, expect, it, vi } from "vitest";
import { remaining } from "../src/core/remaining";
import type { SearchOutcome } from "../src/generated/SearchOutcome";

vi.stubGlobal("document", { documentElement: { lang: "" } });
vi.stubGlobal("navigator", { language: "en" });
const { applyLanguage, tr } = await import("../src/i18n");

/** All of them: the compiler complains if one is added and not named here. */
const OUTCOMES: Record<SearchOutcome, true> = {
  not_run: true,
  refused: true,
  no_solution: true,
  solutions: true,
  combination_limit: true,
  solution_limit: true,
  time_limit: true,
  cancelled: true,
  failed: true,
};
const COMPLETE = ["solutions", "no_solution"];

const words = (outcome: SearchOutcome, structures: number) => {
  const { key, values } = remaining({
    is: "done",
    outcome,
    structures,
    assignments: structures,
    seconds: 5,
    message: null,
  });
  return tr(key, values);
};

describe("the ways a search can end", () => {
  for (const language of ["en", "de"] as const) {
    for (const found of [0, 1, 7]) {
      it(`are told apart with ${found} found, ${language}`, () => {
        applyLanguage(language);
        const all = (Object.keys(OUTCOMES) as SearchOutcome[]).filter(o => o !== (found ? "no_solution" : "solutions"));
        const said = all.map(o => words(o, found));
        expect(new Set(said).size).toBe(all.length);
        // An incomplete search must not read like a complete one.
        for (const o of all.filter(o => !COMPLETE.includes(o))) {
          expect(words(o, found)).not.toBe(words("solutions", found));
          expect(words(o, found)).not.toBe(words("no_solution", found));
        }
      });
    }
  }
});
