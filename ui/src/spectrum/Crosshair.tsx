/** Lines that follow the pointer in every spectrum with the same nucleus. Moved directly, without rendering. */
import { useEffect, useRef } from "react";
import { ppm } from "../i18n";
import { type Span, toPixel } from "./scale";
import { watchCursor } from "./views";

interface Direction {
  nucleus: string | null;
  span: Span;
  length: number;
}

export function Crosshair({ x, y }: { x: Direction; y: Direction | null }) {
  const vertical = useRef<SVGGElement>(null);
  const horizontal = useRef<SVGGElement>(null);
  const latest = useRef({ x, y });
  latest.current = { x, y };
  useEffect(
    () =>
      watchCursor(cursor => {
        const place = (group: SVGGElement | null, d: Direction | null, down: boolean) => {
          if (!group || !d) return;
          const value = d.nucleus ? cursor[d.nucleus] : undefined;
          const at = value === undefined ? -1 : toPixel(d.span, d.length, value);
          if (value === undefined || at < 0 || at > d.length) {
            group.style.display = "none";
            return;
          }
          group.style.display = "";
          group.setAttribute("transform", down ? `translate(0 ${at.toFixed(1)})` : `translate(${at.toFixed(1)} 0)`);
          const text = group.querySelector("text");
          if (text) text.textContent = ppm(value, d.nucleus === "1H" ? 3 : 2);
        };
        place(vertical.current, latest.current.x, false);
        place(horizontal.current, latest.current.y, true);
      }),
    [],
  );
  return (
    <g className="crosshair" aria-hidden="true">
      <g ref={vertical} style={{ display: "none" }}>
        <path d={`M0 0V${y?.length ?? 4000}`} />
        <text x={4} y={12} />
      </g>
      {y ? (
        <g ref={horizontal} style={{ display: "none" }}>
          <path d={`M0 0H${x.length}`} />
          <text x={x.length - 4} y={-4} textAnchor="end" />
        </g>
      ) : null}
    </g>
  );
}
