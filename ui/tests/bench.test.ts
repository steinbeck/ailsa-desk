import { expect, test, vi } from "vitest";

vi.mock("../src/core/client", () => ({ request: async () => {}, run: async () => {}, Refused: class {} }));
vi.mock("../src/core/notice", () => ({ attempt: async () => {} }));
vi.mock("../src/core/project", () => ({ useProject: { getState: () => ({}), subscribe: () => () => {} } }));
vi.mock("../src/i18n", () => ({ said: () => "" }));

const { measuredPoints, sizesFor } = await import("../src/spectrum/bench");

test("sizes go from half the recorded points to eight times as many, with the one in use", () => {
  expect(sizesFor(128, 256)).toEqual([64, 128, 256, 512]);
  expect(sizesFor(128, 2048)).toEqual([64, 128, 256, 512, 2048]);
  expect(sizesFor(null, 256)).toEqual([256]);
});

test("the points of the other dimension are not offered for this one", () => {
  const signal = { dimension: 1, points: 2048 } as Parameters<typeof measuredPoints>[0]["signal"];
  expect(measuredPoints({ signal, dimension: 1 })).toBe(2048);
  expect(measuredPoints({ signal, dimension: 0 })).toBeNull();
  expect(measuredPoints({ signal: null, dimension: 0 })).toBeNull();
});
