/** Axes: from matrix index to shift and to pixel, and the numbers written along them. */

export interface Axis {
  size: number;
  /** Value of the first point and difference to the next, referencing included. */
  first: number;
  step: number;
  nucleus: string | null;
  unit: string;
}

/** What is visible of an axis: value at the left (or top) edge, then at the other one. */
export type Span = readonly [number, number];

export const valueAt = (axis: Axis, index: number): number => axis.first + index * axis.step;
export const indexAt = (axis: Axis, value: number): number => (value - axis.first) / axis.step;

/** All of an axis, half a point beyond the first and the last one. Shifts and wavenumbers fall from left to right. */
export function whole(axis: Axis): Span {
  const a = valueAt(axis, -0.5);
  const b = valueAt(axis, axis.size - 0.5);
  const falling = axis.unit === "ppm" || axis.unit === "1/cm";
  return falling === a > b ? [a, b] : [b, a];
}

export const toPixel = (span: Span, length: number, value: number): number =>
  ((value - span[0]) / (span[1] - span[0])) * length;
export const fromPixel = (span: Span, length: number, pixel: number): number =>
  span[0] + (pixel / length) * (span[1] - span[0]);

/** Zooms around a value; never beyond the whole axis, never below a few points. */
export function zoomed(span: Span, around: number, factor: number, axis: Axis): Span {
  return limited([around + (span[0] - around) * factor, around + (span[1] - around) * factor], axis);
}

export function limited(span: Span, axis: Axis): Span {
  const all = whole(axis);
  const direction = Math.sign(all[1] - all[0]);
  const most = Math.abs(all[1] - all[0]);
  const least = Math.min(most, Math.abs(axis.step) * 6);
  const length = Math.min(most, Math.max(least, Math.abs(span[1] - span[0])));
  const middle = (span[0] + span[1]) / 2;
  let start = middle - (direction * length) / 2;
  if ((start - all[0]) * direction < 0) start = all[0];
  if ((start + direction * length - all[1]) * direction > 0) start = all[1] - direction * length;
  return [start, start + direction * length];
}

export interface Tick {
  value: number;
  text: string;
  /** Long ticks carry a number. */
  major: boolean;
}

export function ticks(span: Span, length: number, room: number): Tick[] {
  const width = Math.abs(span[1] - span[0]);
  if (!(width > 0) || length < 10) return [];
  const rough = (width * room) / length;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map(m => m * power).find(s => s >= rough) ?? 10 * power;
  const minor = step / (Math.round(step / power) === 2 ? 4 : 5);
  const digits = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  const from = Math.min(...span);
  const to = Math.max(...span);
  const list: Tick[] = [];
  for (let k = Math.ceil(from / minor - 1e-9); k * minor <= to + 1e-9; k++) {
    const value = k * minor;
    const major = Math.abs(value / step - Math.round(value / step)) < 1e-6;
    list.push({ value, major, text: major ? value.toFixed(digits).replace(/^-(0\.?0*)$/, "$1") : "" });
  }
  return list;
}
