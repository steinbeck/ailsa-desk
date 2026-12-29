import { expect, test, vi } from "vitest";
import type { Correlation } from "../src/generated/Correlation";

// The texts tell the page their language as soon as they are loaded.
vi.stubGlobal("document", { documentElement: {} });
vi.stubGlobal("navigator", { language: "en-GB" });
const { chosenBy } = await import("../src/stage/report/words");
const { ppm } = await import("../src/i18n");

const link = (from: string, status: string, proposed: string | null) =>
  ({ origin: { from, model: "model-x" }, status, proposed }) as unknown as Correlation;

test("a report tells a choice of the app from a decision of somebody", () => {
  expect(chosenBy(link("computed", "used", "used"))).toBe("");
  expect(chosenBy(link("human", "used", "used"))).toBe("a person, as the app");
  expect(chosenBy(link("ai", "used", "held"))).toBe("model-x; the app: held back");
  expect(chosenBy(link("human", "used", null))).toBe("a person");
});

test("a five goes up, as in the core", () => {
  expect([ppm(1.085), ppm(2.675), ppm(-0.005), ppm(1.0849), ppm(29.65, 1)]).toEqual([
    "1.09",
    "2.68",
    "-0.01",
    "1.08",
    "29.7",
  ]);
});
