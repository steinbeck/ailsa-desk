import { expect, test, vi } from "vitest";
import type { Correlation } from "../src/generated/Correlation";

// The texts tell the page their language as soon as they are loaded.
vi.stubGlobal("document", { documentElement: {} });
vi.stubGlobal("navigator", { language: "en-GB" });
const { reasonOf } = await import("../src/stage/report/words");

const because = (en: string) => reasonOf({ basis: { en, de: en } } as Correlation);

test("the reason leaves out the strength, which has a column of its own", () => {
  expect(because("57 × noise")).toBe("");
  expect(because("18 × noise, 15 % of the strongest correlation")).toBe("15 % of the strongest correlation");
  expect(because("within a streak of noise")).toBe("within a streak of noise");
  expect(because("weaker than 9 × noise")).toBe("weaker than 9 × noise");
});
