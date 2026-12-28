/** Drawing a 1D spectrum: for every column of the screen the smallest and the largest value, so no line gets lost. */
import { type Axis, indexAt, type Span } from "./scale";

export function drawTrace(
  context: CanvasRenderingContext2D,
  values: Float32Array,
  axis: Axis,
  span: Span,
  /** Area in CSS pixels; for a vertical trace the values grow to the left. */
  area: { width: number; height: number; vertical?: boolean },
  /** Pixels per unit of the data and the line of zero, from the base of the area. */
  scale: number,
  zero: number,
): void {
  const along = area.vertical ? area.height : area.width;
  const across = area.vertical ? area.width : area.height;
  const from = indexAt(axis, span[0]);
  const perPixel = (indexAt(axis, span[1]) - from) / along;
  const put = (position: number, value: number, first: boolean) => {
    // Values far outside the area are cut: some drivers draw nonsense for huge coordinates.
    const depth = Math.max(-across, Math.min(2 * across, across - zero - value * scale));
    const [x, y] = area.vertical ? [depth, position] : [position, depth];
    if (first) context.moveTo(x, y);
    else context.lineTo(x, y);
  };
  context.beginPath();
  if (Math.abs(perPixel) <= 1.5) {
    const a = Math.max(0, Math.floor(Math.min(from, from + perPixel * along)) - 1);
    const b = Math.min(values.length - 1, Math.ceil(Math.max(from, from + perPixel * along)) + 1);
    for (let i = a; i <= b; i++) put((i - from) / perPixel, values[i] ?? 0, i === a);
  } else {
    const columns = Math.ceil(along * 2);
    let first = true;
    for (let c = 0; c < columns; c++) {
      const p = from + (c / 2) * perPixel;
      const q = p + perPixel / 2;
      const a = Math.max(0, Math.ceil(Math.min(p, q)));
      const b = Math.min(values.length, Math.ceil(Math.max(p, q)));
      if (b <= a) continue;
      let low = Infinity;
      let high = -Infinity;
      let lowFirst = true;
      for (let i = a; i < b; i++) {
        const v = values[i] as number;
        if (v < low) {
          low = v;
          lowFirst = false;
        }
        if (v > high) {
          high = v;
          lowFirst = true;
        }
      }
      put(c / 2, lowFirst ? low : high, first);
      first = false;
      if (low !== high) put(c / 2, lowFirst ? high : low, false);
    }
  }
  context.stroke();
}

/** Largest magnitude in the visible part, for scaling. */
export function largest(values: Float32Array, axis: Axis, span: Span): number {
  const p = indexAt(axis, span[0]);
  const q = indexAt(axis, span[1]);
  let most = 0;
  for (
    let i = Math.max(0, Math.floor(Math.min(p, q)));
    i <= Math.min(values.length - 1, Math.ceil(Math.max(p, q)));
    i++
  ) {
    most = Math.max(most, Math.abs(values[i] as number));
  }
  return most;
}
