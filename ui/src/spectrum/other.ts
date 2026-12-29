/** What is different for spectra that are not NMR: axes with uneven steps, single lines, bands that point down. */
import type { SpectrumData } from "./data";
import { nearestTop } from "./place";
import { type Axis, fromPixel, indexAt, type Span, toPixel, valueAt } from "./scale";

export const isNmr = (data: SpectrumData): boolean => data.axes.every(a => a.unit === "ppm" || a.unit === "Hz");

const extents = new WeakMap<Float32Array, readonly [number, number]>();

/** Lowest and highest value; the numbers of the core start at 0, which a transmission spectrum may be far from. */
export function extent(data: SpectrumData): readonly [number, number] {
  const known = extents.get(data.values);
  if (known) return known;
  let [low, high] = [Infinity, -Infinity];
  for (const v of data.values) {
    if (v < low) low = v;
    if (v > high) high = v;
  }
  if (data.sticks) low = 0;
  const found = low < high ? ([low, high] as const) : ([0, 1] as const);
  extents.set(data.values, found);
  return found;
}

/** Signals in both directions, as in DEPT: the zero line then lies in the middle. */
const isTwoSided = (data: SpectrumData): boolean => isNmr(data) && data.low < -0.12 * data.high;

/** Part of the height below the zero line. */
export const shareBelow = (data: SpectrumData): number => (!isNmr(data) ? 0.03 : isTwoSided(data) ? 0.5 : 0.05);

/**
 * Where zero lies and how many pixels a unit of the data takes, so that the largest signal fills the height. The same for
 * every spectrum in a picture, or heights could not be compared.
 */
export function fitted(
  data: SpectrumData,
  height: number,
  above: number,
  below: number,
  gain: number,
  /** Signals may point down any moment, because settings are being tried out. */
  eitherWay = isTwoSided(data),
): { base: number; scale: number } {
  const room = Math.max(10, height - above - below) * gain;
  if (isNmr(data)) {
    return { base: height - below, scale: room / Math.max(data.high, eitherWay ? -data.low : 0, 1e-30) };
  }
  const [low, high] = extent(data);
  const scale = room / (high - low);
  // Bands of a transmission spectrum hang from the top, everything else stands on the lowest value.
  return { base: data.down ? above + high * scale : height - below + low * scale, scale };
}

/** Index of the point nearest to a position. */
export function pointAt(data: SpectrumData, at: number): number {
  const { x } = data;
  const axis = data.axes[0] as Axis;
  if (!x) return Math.min(axis.size - 1, Math.max(0, Math.round(indexAt(axis, at))));
  const rising = (x[0] ?? 0) <= (x.at(-1) ?? 0);
  let [a, b] = [0, x.length - 1];
  while (b - a > 1) {
    const middle = (a + b) >> 1;
    if ((x[middle] as number) < at === rising) a = middle;
    else b = middle;
  }
  return Math.abs((x[a] ?? 0) - at) <= Math.abs((x[b] ?? 0) - at) ? a : b;
}

export const positionOf = (data: SpectrumData, i: number): number => data.x?.[i] ?? valueAt(data.axes[0] as Axis, i);

/** The signal next to a position, looking only so far: a maximum, or a minimum where bands point down. */
export function topNear(data: SpectrumData, at: number, reach: number): number {
  if (isNmr(data)) return nearestTop(data.values, data.axes[0] as Axis, at, reach);
  const [p, q] = [pointAt(data, at - reach), pointAt(data, at + reach)];
  let best = -1;
  for (let i = Math.min(p, q); i <= Math.max(p, q); i++) {
    if (Math.abs(positionOf(data, i) - at) > reach) continue;
    const [v, most] = [data.values[i] ?? 0, data.values[best] ?? 0];
    if (best < 0 || (data.down ? v < most : v > most)) best = i;
  }
  return best < 0 ? at : positionOf(data, best);
}

/** Digits a position is written with: as many as the instrument is likely to mean. */
export function digitsOf(data: SpectrumData): number {
  const { unit, nucleus } = data.axes[0] ?? { unit: "", nucleus: null };
  if (unit === "m/z") return 4;
  if (unit === "1/cm") return 0;
  if (unit === "nm") return 1;
  return nucleus === "1H" ? 2 : 1;
}

/** Threshold to start with, as a multiple of the noise: a twentieth of the largest signal, or 8 for NMR. */
export function usualThreshold(data: SpectrumData | null, usual: number): number {
  if (!data || isNmr(data) || !(data.noise > 0)) return usual;
  const [low, high] = extent(data);
  return Math.max(2, (0.05 * (high - low)) / data.noise);
}

/** Draws points at uneven distances: single lines from zero, or a curve through them. */
export function drawPoints(
  context: CanvasRenderingContext2D,
  data: SpectrumData,
  span: Span,
  width: number,
  height: number,
  scale: number,
  base: number,
): void {
  const x = data.x ?? new Float64Array();
  const row = (v: number) => Math.max(-height, Math.min(2 * height, base - v * scale));
  const ends = [pointAt(data, span[0]), pointAt(data, span[1])] as const;
  const [from, to] = [Math.max(0, Math.min(...ends) - 1), Math.min(x.length - 1, Math.max(...ends) + 1)];
  context.beginPath();
  if (data.sticks) {
    // Of the lines that share a column of the screen the tallest is enough.
    const tallest = new Map<number, number>();
    for (let i = from; i <= to; i++) {
      const column = Math.round(toPixel(span, width, x[i] as number) * 2) / 2;
      const v = data.values[i] ?? 0;
      if (v > (tallest.get(column) ?? 0)) tallest.set(column, v);
    }
    for (const [column, v] of tallest) {
      context.moveTo(column, base);
      context.lineTo(column, row(v));
    }
  } else {
    for (let i = from; i <= to; i++) context.lineTo(toPixel(span, width, x[i] as number), row(data.values[i] ?? 0));
  }
  context.stroke();
}

/** How far from a signal a click still means it, in pixels. */
export const AIM = 12;

export const reachOf = (span: Span, width: number, pixels: number): number =>
  Math.abs(fromPixel(span, width, pixels) - span[0]);
