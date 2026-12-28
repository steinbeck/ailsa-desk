/**
 * What the measurement can tell apart, drawn to scale in the corner like the bar on a map, and brackets where signals of
 * two atoms lie closer than that.
 */
import { useAll } from "../core/project";
import { useLit } from "../core/selection";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, tr } from "../i18n";
import { axisName } from "./AxisLine";
import { tooClose, useResolution } from "./resolution";
import { type Span, toPixel } from "./scale";

export function RealResolution({
  spectrum,
  x,
  y,
  width,
  height,
}: {
  spectrum: Spectrum;
  x: Span;
  y: Span;
  width: number;
  height: number;
}) {
  const resolution = useResolution(spectrum);
  const atoms = useAll("atom");
  const lit = useLit();
  const [f1, f2] = resolution ?? [];
  if (!f1?.ppm || !f2?.ppm || width === 0) return null;
  const tall = (f1.ppm / Math.abs(y[1] - y[0])) * height;
  const wide = Math.max(1.5, (f2.ppm / Math.abs(x[1] - x[0])) * width);
  const close = tooClose(atoms, f1.nucleus, f1.ppm);
  const name = axisName(f1.nucleus, "ppm");
  return (
    <g className="resolution">
      {tall >= 3 && tall < height / 2 ? (
        <g transform={`translate(10 ${(height - 10 - tall).toFixed(1)})`}>
          <title>
            {tr("resolution.text", {
              axis: name,
              ppm: ppm(f1.ppm),
              other: axisName(f2.nucleus, "ppm"),
              otherPpm: ppm(f2.ppm, 3),
            })}
          </title>
          <rect width={Math.max(8, wide)} height={tall} className="resolution-reach" />
          <rect width={wide} height={tall} />
          <text x={Math.max(wide, 2) + 5} y={tall - 1}>
            {ppm(f1.ppm, f1.ppm < 0.1 ? 3 : 1)} ppm
          </text>
        </g>
      ) : null}
      {close.map(({ atoms: [a, b], by }) => {
        const [p, q] = [toPixel(y, height, a.shift ?? 0), toPixel(y, height, b.shift ?? 0)];
        if (q < 0 || p > height) return null;
        return (
          <g key={`${a.id} ${b.id}`} className="too-close" data-lit={lit.has(a.id) || lit.has(b.id) || undefined}>
            <title>{tr("resolution.close", { a: ppm(a.shift ?? 0), b: ppm(b.shift ?? 0), by: ppm(by) })}</title>
            <path d={`M${width - 2} ${p.toFixed(1)}h-6V${q.toFixed(1)}h6`} />
            <rect x={width - 12} y={p - 2} width={12} height={q - p + 4} className="resolution-reach" />
          </g>
        );
      })}
    </g>
  );
}
