/** The pivot of a phase correction as a line that can be dragged. Its number stands in the panel beside the spectrum. */
import { useRef } from "react";
import { tr } from "../i18n";
import { setPivot, useBench } from "./bench";
import { type Axis, fromPixel, indexAt, type Span, toPixel, valueAt } from "./scale";

export function Pivot({
  spectrum,
  dimension,
  axis,
  span,
  length,
  height,
}: {
  spectrum: string;
  dimension: number;
  axis: Axis;
  span: Span;
  length: number;
  height: number;
}) {
  const d = useBench(s => (s.id === spectrum ? s.recipe?.dims[dimension] : undefined));
  const area = useRef<SVGGElement>(null);
  if (!d || d.magnitude) return null;
  const at = toPixel(span, length, valueAt(axis, d.pivot * axis.size));
  if (at < -1 || at > length + 1) return null;
  return (
    <g
      ref={area}
      className="pivot"
      transform={`translate(${at.toFixed(1)} 0)`}
      onPointerDown={e => {
        if (e.button !== 0) return;
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={e => {
        const box = area.current?.ownerSVGElement?.getBoundingClientRect();
        if (!e.currentTarget.hasPointerCapture(e.pointerId) || !box) return;
        e.stopPropagation();
        setPivot(dimension, indexAt(axis, fromPixel(span, length, e.clientX - box.left)) / axis.size);
      }}
    >
      <title>{tr("process.pivot")}</title>
      <path className="pivot-reach" d={`M0 0V${height}`} />
      <path className="pivot-line" d={`M0 0V${height}`} />
      <path className="pivot-grip" d={`M0 ${height - 12}l5 5l-5 5l-5 -5z`} />
    </g>
  );
}
