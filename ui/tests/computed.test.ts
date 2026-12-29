import { expect, test } from "vitest";
import { lines, reducedBy, valuesUnder } from "../src/spectrum/computed";
import type { Look, Matrix, Window2D } from "../src/spectrum/contours";

/** The copies as WebGL demands and the core makes them; what is left over goes into the last row and column. */
function matrixWith(rows: number, columns: number, peaks: readonly (readonly [number, number, number])[]): Matrix {
  const levels: [number, number][] = [[columns, rows]];
  while (Math.max(...(levels.at(-1) as [number, number])) > 1) {
    const [w, h] = levels.at(-1) as [number, number];
    levels.push([Math.max(w >> 1, 1), Math.max(h >> 1, 1)]);
  }
  const values = new Float32Array(levels.reduce((sum, [w, h]) => sum + w * h, 0));
  let start = 0;
  levels.forEach(([w, h], level) => {
    for (const [r, c, v] of peaks) {
      const i = start + Math.min(r >> level, h - 1) * w + Math.min(c >> level, w - 1);
      if (Math.abs(v) > Math.abs(values[i] as number)) values[i] = v;
    }
    start += w * h;
  });
  return { width: columns, height: rows, levels, values };
}

const whole = (m: Matrix): Window2D => ({ left: -0.5, right: m.width - 0.5, top: -0.5, bottom: m.height - 0.5 });

/** The pixel an index falls on. */
const pixel = (index: number, from: number, to: number, pixels: number) =>
  ((index - from) / (to - from)) * pixels - 0.5;

function strongest(under: Float32Array, width: number): [number, number, number] {
  let at = 0;
  under.forEach((v, i) => {
    if (Math.abs(v) > Math.abs(under[at] as number)) at = i;
  });
  return [Math.floor(at / width), at % width, under[at] as number];
}

/** First and last row, first and last column of the pixels that show the peak at its full height. */
function extent(under: Float32Array, width: number): [number, number, number, number] {
  let [top, bottom, left, right] = [Number.POSITIVE_INFINITY, -1, Number.POSITIVE_INFINITY, -1];
  const most = Math.abs(strongest(under, width)[2]);
  under.forEach((v, i) => {
    if (Math.abs(v) < most * 0.99) return;
    const [r, c] = [Math.floor(i / width), i % width];
    [top, bottom, left, right] = [Math.min(top, r), Math.max(bottom, r), Math.min(left, c), Math.max(right, c)];
  });
  return [top, bottom, left, right];
}

/** How far a pixel lies outside a stretch. */
const beyond = (at: number, from: number, to: number) => Math.max(from - at, at - to, 0);

const SIZES: [number, number][] = [
  [1640, 2048],
  [820, 1024],
  [1281, 512],
  [206, 512],
  [6554, 512],
  [1000, 1023],
  [3, 4096],
  [4097, 5],
  [300, 20011],
  [1, 777],
];

test.each(SIZES)("%i x %i: a peak anywhere is seen, at the pixel its index falls on", (rows, columns) => {
  const [width, height] = [317, 211];
  // The corners, their neighbours, and places all over.
  const some = (n: number) =>
    [...new Set([0, 1, n >> 1, Math.floor((n * 2) / 3), n - 2, n - 1])].filter(i => i >= 0 && i < n);
  for (const r of some(rows))
    for (const c of some(columns)) {
      const m = matrixWith(rows, columns, [[r, c, -7]]);
      const w = whole(m);
      const under = valuesUnder(m, w, width, height);
      expect(strongest(under, width)[2], `peak ${r}, ${c} is there with its sign`).toBeLessThan(-6);
      const [top, bottom, left, right] = extent(under, width);
      const [ey, ex] = [pixel(r, w.top, w.bottom, height), pixel(c, w.left, w.right, width)];
      // A copy knows a place no better than its cell, which is no wider than a pixel; the last one may be nearly two.
      expect(beyond(ex, left, right), `peak ${r}, ${c}: columns ${left} to ${right}, expected ${ex}`).toBeLessThan(1.5);
      expect(beyond(ey, top, bottom), `peak ${r}, ${c}: rows ${top} to ${bottom}, expected ${ey}`).toBeLessThan(1.5);
      // And nowhere else: no wider than three pixels or half the way to the next point.
      expect(right - left).toBeLessThanOrEqual(Math.max(3, (width / columns) * 0.6));
      // A single row fills the height.
      expect(bottom - top).toBeLessThanOrEqual(rows === 1 ? height : Math.max(3, (height / rows) * 0.6));
    }
});

test("magnified, a peak lies exactly where it belongs, also mirrored", () => {
  const m = matrixWith(1281, 511, [[1277, 507, 5]]);
  const w: Window2D = { left: 515.5, right: 500.5, top: 1270.5, bottom: 1284.5 };
  const [top, bottom, left, right] = extent(valuesUnder(m, w, 600, 560), 600);
  expect((left + right) / 2).toBeCloseTo(pixel(507, w.left, w.right, 600), 0);
  expect((top + bottom) / 2).toBeCloseTo(pixel(1277, w.top, w.bottom, 560), 0);
});

test("lines surround a peak, broken ones a negative peak, and nothing is drawn where nothing is", () => {
  const look: Look = { base: 1, factor: 1.35, count: 28, positive: [0, 0, 1], negative: [1, 0, 0] };
  const m = matrixWith(41, 41, [
    [10, 10, 9],
    [30, 30, -9],
  ]);
  const [w, h] = [410, 410];
  const pixels = lines(valuesUnder(m, whole(m), w, h), w, h, look, reducedBy(whole(m), w, h), 1);
  const ink = (r: number, c: number) => {
    let [blue, red, faint] = [0, 0, 0];
    for (let y = (r - 2) * 10; y < (r + 2) * 10; y++)
      for (let x = (c - 2) * 10; x < (c + 2) * 10; x++) {
        const i = (y * w + x) * 4;
        const a = pixels[i + 3] as number;
        if (a > 100 && pixels[i + 2]) blue++;
        if (a > 100 && pixels[i]) red++;
        if (a > 0 && a < 60 && pixels[i]) faint++;
      }
    return { blue, red, faint };
  };
  expect(ink(10, 10).blue).toBeGreaterThan(100);
  expect(ink(10, 10).red).toBe(0);
  expect(ink(30, 30).red).toBeGreaterThan(50);
  expect(ink(30, 30).faint).toBeGreaterThan(20);
  expect(ink(10, 30)).toEqual({ blue: 0, red: 0, faint: 0 });
});
