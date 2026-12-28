/** Where things of a 1D spectrum lie on the screen. */
import { type Axis, indexAt, type Span, valueAt } from "./scale";

export interface Place {
  x: Span;
  width: number;
  height: number;
  /** Pixel row of the value 0 and pixels per unit of the data. */
  base: number;
  scale: number;
}

/** Top of the signal next to a position, between the points, or the position itself if nothing stands out there. */
export function nearestTop(
  values: ArrayLike<number>,
  axis: Axis,
  at: number,
  /** How far to look, in axis units. */
  reach: number,
): number {
  const from = Math.max(1, Math.floor(indexAt(axis, at) - Math.abs(reach / axis.step)));
  const to = Math.min(axis.size - 2, Math.ceil(indexAt(axis, at) + Math.abs(reach / axis.step)));
  let best = -1;
  for (let i = from; i <= to; i++) {
    const [a, v, b] = [Math.abs(values[i - 1] ?? 0), Math.abs(values[i] ?? 0), Math.abs(values[i + 1] ?? 0)];
    // Where nothing changes there is no top.
    const top = v >= a && v >= b && v > Math.min(a, b);
    if (top && (best < 0 || v > Math.abs(values[best] ?? 0))) best = i;
  }
  return best < 0 ? at : valueAt(axis, best + summit(values, best));
}

/** Distance of the top of a parabola through three points from the middle one, in points. */
export function summit(values: ArrayLike<number>, i: number, stride = 1): number {
  const [a, b, c] = [values[i - stride] ?? 0, values[i] ?? 0, values[i + stride] ?? 0];
  const bend = a - 2 * b + c;
  return bend === 0 ? 0 : Math.max(-0.5, Math.min(0.5, (0.5 * (a - c)) / bend));
}

/** The same for a matrix, row after row. */
export function nearestTop2D(
  values: ArrayLike<number>,
  axes: readonly [Axis, Axis],
  at: readonly [number, number],
  reach: readonly [number, number],
): [number, number] {
  const [f1, f2] = axes;
  const range = (axis: Axis, v: number, r: number): [number, number] => [
    Math.max(1, Math.round(indexAt(axis, v) - Math.abs(r / axis.step))),
    Math.min(axis.size - 2, Math.round(indexAt(axis, v) + Math.abs(r / axis.step))),
  ];
  const [r0, r1] = range(f1, at[0], reach[0]);
  const [c0, c1] = range(f2, at[1], reach[1]);
  let best = -1;
  for (let r = r0; r <= r1; r++) {
    for (let c = c0; c <= c1; c++) {
      const i = r * f2.size + c;
      if (best < 0 || Math.abs(values[i] ?? 0) > Math.abs(values[best] ?? 0)) best = i;
    }
  }
  if (best < 0) return [at[0], at[1]];
  const [r, c] = [Math.floor(best / f2.size), best % f2.size];
  return [valueAt(f1, r + summit(values, best, f2.size)), valueAt(f2, c + summit(values, best))];
}
