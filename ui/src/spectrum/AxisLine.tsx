import { tr } from "../i18n";
import type { Span } from "./scale";
import { ticks, toPixel } from "./scale";

/** Ticks and numbers along an edge of a spectrum. */
export function AxisLine({
  span,
  length,
  side,
  name,
}: {
  span: Span;
  length: number;
  side: "bottom" | "right";
  name: string;
}) {
  const list = ticks(span, length, side === "bottom" ? 62 : 44);
  return side === "bottom" ? (
    <svg className="axis" width={length} height={30} role="img" aria-label={name}>
      {list.map(t => {
        const x = toPixel(span, length, t.value);
        return (
          <g key={t.value}>
            <path d={`M${x.toFixed(1)} 0V${t.major ? 6 : 3}`} />
            {t.major && x > 12 && x < length - 46 ? (
              <text x={x} y={18} textAnchor="middle">
                {t.text}
              </text>
            ) : null}
          </g>
        );
      })}
      <text x={length - 2} y={18} textAnchor="end" className="axis-name">
        {name}
      </text>
    </svg>
  ) : (
    <svg className="axis" width={42} height={length} role="img" aria-label={name}>
      {list.map(t => {
        const y = toPixel(span, length, t.value);
        return (
          <g key={t.value}>
            <path d={`M0 ${y.toFixed(1)}H${t.major ? 6 : 3}`} />
            {t.major && y > 20 && y < length - 6 ? (
              <text x={9} y={y + 4}>
                {t.text}
              </text>
            ) : null}
          </g>
        );
      })}
      <text x={9} y={11} className="axis-name">
        {name}
      </text>
    </svg>
  );
}

export function axisName(nucleus: string | null, unit: string): string {
  // The rows of a series: single spectra, not a second shift.
  if (unit === "row") return tr("axis.row");
  if (unit === "") return tr("axis.points");
  if (!nucleus) return unit === "1/cm" ? "cm⁻¹" : unit;
  const [, mass = "", element = nucleus] = nucleus.match(/^(\d+)(\D+)$/) ?? [];
  return `${mass.replace(/\d/g, d => "⁰¹²³⁴⁵⁶⁷⁸⁹"[Number(d)] ?? d)}${element}${unit === "ppm" ? "" : ` ${unit}`}`;
}
