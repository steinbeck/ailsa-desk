/** Choosing a region with the keys: what each key does, and when two corners are one place. */
import { expect, test } from "vitest";
import { type Choosing, type Extent, isPoint, press } from "../src/spectrum/region";

const size = [600, 400] as const;
const plane: Extent = { is: "plane" };
const stretch: Extent = { is: "stretch" };
const key = (name: string, more = {}) => ({ key: name, shiftKey: false, altKey: false, ...more });
const start: Choosing = { at: [300, 200], from: null };

/** Presses keys one after the other, as long as there is something to choose. */
function play(extent: Extent, ...keys: ReturnType<typeof key>[]): Choosing | "take" | "stop" | null {
  let now: Choosing | "take" | "stop" | null = start;
  for (const k of keys) if (now && typeof now === "object") now = press(now, k, size, extent);
  return now;
}

test("arrows move by pixels, far with Shift, one with Alt, and stay inside", () => {
  expect(play(plane, key("ArrowRight"), key("ArrowUp"))).toEqual({ at: [305, 195], from: null });
  expect(play(plane, key("ArrowLeft", { shiftKey: true }))).toEqual({ at: [250, 200], from: null });
  expect(play(plane, key("ArrowDown", { altKey: true }))).toEqual({ at: [300, 201], from: null });
  const far = Array.from({ length: 20 }, () => key("ArrowRight", { shiftKey: true }));
  expect(play(plane, ...far)).toEqual({ at: [600, 200], from: null });
});

test("the first Enter keeps a corner, the second takes what lies between", () => {
  expect(play(plane, key("Enter"), key("ArrowRight"), key("ArrowDown"))).toEqual({ at: [305, 205], from: [300, 200] });
  expect(play(plane, key("Enter"), key("ArrowRight"), key("Enter"))).toBe("take");
  expect(play(plane, key("Enter"), key("Escape"))).toBe("stop");
});

test("in one dimension up and down stay the intensity, unless a height is asked for", () => {
  expect(press(start, key("ArrowUp"), size, stretch)).toBeNull();
  expect(press(start, key("+"), size, plane)).toBeNull();
  // The box for signals hangs from the edge, its other side is the threshold.
  const level: Extent = { is: "level", edge: 0 };
  expect(play(level, key("Enter"), key("ArrowRight"), key("ArrowDown"))).toEqual({ at: [305, 205], from: [300, 0] });
});

test("two corners at one place are a click", () => {
  expect(isPoint({ at: [301, 201], from: [300, 200] }, plane)).toBe(true);
  expect(isPoint({ at: [300, 240], from: [300, 200] }, plane)).toBe(false);
  expect(isPoint({ at: [300, 240], from: [300, 0] }, { is: "level", edge: 0 })).toBe(true);
  expect(isPoint({ at: [310, 200], from: [300, 200] }, stretch)).toBe(false);
});
