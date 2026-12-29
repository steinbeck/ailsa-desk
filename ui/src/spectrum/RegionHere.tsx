/** What is being chosen with the keys: a mark in the picture, and in words where it stands and which key does what. */
import { ppm, useT } from "../i18n";
import { axisName } from "./AxisLine";
import type { Choosing } from "./region";
import { type Axis, fromPixel, type Span } from "./scale";

/** Lines through the whole picture and a ring where they meet: also to be seen while the crosshair is off. */
export function RegionMark({
  choosing,
  width,
  height,
  plane,
}: {
  choosing: Choosing | null;
  width: number;
  height: number;
  plane: boolean;
}) {
  if (!choosing) return null;
  const [x, y] = choosing.at.map(v => v.toFixed(1)) as [string, string];
  return (
    <g className="region-mark">
      <path d={plane ? `M${x} 0V${height}M0 ${y}H${width}` : `M${x} 0V${height}`} />
      <circle cx={x} cy={y} r={5} />
    </g>
  );
}

export function RegionWords({
  choosing,
  x,
  y,
}: {
  choosing: Choosing | null;
  x: { axis: Axis; span: Span; length: number };
  /** None in a 1D spectrum. */
  y: { axis: Axis; span: Span; length: number } | null;
}) {
  const t = useT();
  if (!choosing) return null;
  const { at, from } = choosing;
  const along = ({ axis, span, length }: { axis: Axis; span: Span; length: number }, i: 0 | 1) => {
    const digits = axis.nucleus === "13C" || axis.unit === "1/cm" ? 1 : axis.unit === "ppm" ? 3 : 2;
    const said = (point: readonly [number, number]) => ppm(fromPixel(span, length, point[i]), digits).replace("-", "−");
    return `${axisName(axis.nucleus, axis.unit)} ${from ? `${said(from)} – ` : ""}${said(at)}`;
  };
  return (
    <div className="region-words small" data-flat={!y || undefined}>
      <strong role="status">{[...(y ? [along(y, 1)] : []), along(x, 0)].join(", ")}</strong>{" "}
      <span role="status">
        {y ? t(from ? "region.second" : "region.first") : t(from ? "region.secondEnd" : "region.firstEnd")}
      </span>
    </div>
  );
}
