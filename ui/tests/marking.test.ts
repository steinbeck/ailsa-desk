import { expect, test, vi } from "vitest";

vi.mock("../src/core/client", () => ({
  request: async () => [],
  run: async () => ({}),
  Refused: class extends Error {},
  onEvent: () => () => {},
  onClosed: () => () => {},
}));
vi.mock("../src/core/preferences", () => ({ loadPreferences: async () => {}, usePreferences: () => null }));

vi.stubGlobal("document", { documentElement: { lang: "" } });

const { useProject } = await import("../src/core/project");
const { lookForSignals, setThreshold, useMarking } = await import("../src/spectrum/marking");

test("the height for the search stays with its project", () => {
  useProject.setState({ opened: 1 });
  setThreshold("s1", 500);
  lookForSignals("s1", 8);
  expect(useMarking.getState().threshold.s1).toBe(500);
  // The first spectrum of another project has the same number, but nobody chose a height for it.
  useProject.setState({ opened: 2 });
  lookForSignals("s1", 8);
  expect(useMarking.getState().threshold.s1).toBe(8);
});
