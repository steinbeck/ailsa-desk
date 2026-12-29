import { expect, test } from "vitest";
import { glides, type Turn, turned } from "../src/spectrum/wheel";

const turn = (deltaY: number, wheelDeltaY: number, deltaX = 0): Turn => ({ deltaX, deltaY, deltaMode: 0, wheelDeltaY });

// Read from events that Electron 45.8.2 (Chromium 156) made of the numbers of each system, at three text sizes. What the
// systems send stands in Chromium: 100 pixels a notch on Windows, 4 for a slow one on the Mac, 1/40 notch for each pixel of
// a glide on the Mac.
const SEEN: [string, number, Turn, boolean][] = [
  ["Windows, one notch", 1, turn(100, -120), false],
  ["Windows, one notch", 1.2, turn(83.33333, -99), false],
  ["Windows, one notch", 0.8, turn(125, -149), false],
  ["Windows, an eighth of a notch", 1, turn(12.5, -15), false],
  ["Windows, an eighth of a notch", 1.2, turn(10.416666, -12), false],
  ["Windows, an eighth of a notch", 0.8, turn(15.625, -18), false],
  ["Mac, a slow notch", 1, turn(4, -120), false],
  ["Mac, a slow notch", 1.2, turn(3.333333, -99), false],
  ["Mac, a slow notch", 0.8, turn(5, -149), false],
  ["Mac, trackpad", 1, turn(7, -21), true],
  ["Mac, trackpad", 1.2, turn(5.833333, -17), true],
  ["Mac, trackpad", 0.8, turn(8.75, -26), true],
];

test.each(SEEN)("%s at text size %f", (_, zoom, e, trackpad) => {
  expect(glides(e, zoom)).toBe(trackpad);
});

test("without the text size a whole notch would pass for a trackpad only where nothing else tells them apart", () => {
  // Linux, X11 and Wayland: 120 pixels a notch, one unit for each pixel, for wheel and trackpad alike.
  expect(glides(turn(120, -120), 1)).toBe(false);
  expect(glides(turn(100, -100), 1.2)).toBe(false);
  expect(glides(turn(9, -9), 1)).toBe(true);
});

test("sideways is always a glide, lines and pages are always a wheel", () => {
  expect(glides(turn(0, 0, 12), 1)).toBe(true);
  expect(glides({ deltaX: 0, deltaY: 3, deltaMode: 1 }, 1)).toBe(false);
});

test("a slow notch on the Mac counts like a notch, a glide as far as it goes", () => {
  expect(turned(turn(4, -120))).toBe(40);
  expect(turned(turn(-4, 120))).toBe(-40);
  expect(turned(turn(100, -120))).toBe(100);
  expect(turned(turn(12.5, -15))).toBe(12.5);
  expect(turned(turn(7, -21))).toBe(7);
  expect(turned({ deltaX: 0, deltaY: 3, deltaMode: 1 })).toBe(99);
  expect(turned(turn(0, 0))).toBe(0);
});
