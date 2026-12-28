/** The distance between two places, in ppm and in Hz: drag with Alt. */
import { ppm } from "../i18n";
import { type Axis, fromPixel, type Span } from "./scale";

export type Stretch = readonly [readonly [number, number], readonly [number, number]];

interface Direction {
  axis: Axis & { mhz: number | null };
  span: Span;
  length: number;
}

/** `Δ 0.041 ppm, 12.3 Hz`; other units have no second number. */
export function distance({ axis, span, length }: Direction, a: number, b: number): string {
  const by = Math.abs(fromPixel(span, length, b) - fromPixel(span, length, a));
  if (axis.unit !== "ppm") return `Δ ${by.toPrecision(4)} ${axis.unit}`;
  const digits = by < 0.1 ? 4 : 3;
  return axis.mhz ? `Δ ${ppm(by, digits)} ppm, ${ppm(by * axis.mhz, 1)} Hz` : `Δ ${ppm(by, digits)} ppm`;
}

export function Measure({ stretch, x, y }: { stretch: Stretch; x: Direction; y: Direction | null }) {
  const [[ax, ay], [bx, by]] = stretch;
  const wide = Math.abs(bx - ax) > 2;
  const high = y !== null && Math.abs(by - ay) > 2;
  const middle = Math.min(x.length - 80, Math.max(80, (ax + bx) / 2));
  return (
    <g className="measure" aria-hidden="true">
      {wide ? (
        <>
          <path d={`M${ax} ${ay - 7}v14M${bx} ${ay - 7}v14M${ax} ${ay}H${bx}`} />
          <text x={middle} y={ay > 26 ? ay - 11 : ay + 20} textAnchor="middle">
            {distance(x, ax, bx)}
          </text>
        </>
      ) : null}
      {high && y ? (
        <>
          <path d={`M${bx - 7} ${ay}h14M${bx - 7} ${by}h14M${bx} ${ay}V${by}`} />
          <text
            x={bx > x.length - 150 ? bx - 11 : bx + 11}
            y={(ay + by) / 2 + 4}
            textAnchor={bx > x.length - 150 ? "end" : "start"}
          >
            {distance(y, ay, by)}
          </text>
        </>
      ) : null}
    </g>
  );
}
