/** One question at a time: the first keeps its place, and the next comes when it is answered. */
import { expect, test } from "vitest";

import { type Asker, arranged } from "../src/core/asking";

const after = (...steps: [Asker, boolean][]) =>
  steps.reduce<readonly Asker[]>((queue, [who, wants]) => arranged(queue, who, wants), []);

test("whoever came first asks, also if another one comes", () => {
  expect(after(["ai", true], ["formula", true], ["visitor", true])[0]).toBe("ai");
  expect(after(["formula", true], ["ai", true], ["formula", false])[0]).toBe("ai");
});

test("asking again does not change the order, and who no longer waits is gone", () => {
  expect(after(["ai", true], ["formula", true], ["ai", true])).toEqual(["ai", "formula"]);
  expect(after(["ai", true], ["formula", true], ["formula", false])).toEqual(["ai"]);
  expect(after(["visitor", false])).toEqual([]);
});

test("nothing changes for those who look if nothing has changed", () => {
  const queue: readonly Asker[] = ["ai"];
  expect(arranged(queue, "ai", true)).toBe(queue);
  expect(arranged(queue, "formula", false)).toBe(queue);
});
