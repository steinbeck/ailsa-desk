/**
 * Lines that follow the pointer in every spectrum with the same nucleus. Moved directly, without rendering. Mirrored, a
 * spectrum with a diagonal also shows where the partner on the other side lies.
 */
import { useEffect, useRef } from "react";
import { ppm } from "../i18n";
import { type Span, toPixel } from "./scale";
import { useViews, watchCursor } from "./views";

interface Direction {
  nucleus: string | null;
  span: Span;
  length: number;
}

export function Crosshair({ x, y }: { x: Direction; y: Direction | null }) {
  const mode = useViews(s => s.crosshair);
  const group = useRef<SVGGElement>(null);
  const latest = useRef({ x, y });
  latest.current = { x, y };
  // Here too when another part is shown: the lines stand at a shift, not at a place on the screen.
  const shown = `${x.span} ${x.length} ${y?.span} ${y?.length}`;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `shown` says when
  useEffect(() => {
    if (mode === "off") return;
    return watchCursor(cursor => {
      const lines = group.current?.children;
      if (!lines) return;
      const place = (line: Element | undefined, d: Direction | null, value: number | undefined, down: boolean) => {
        if (!(line instanceof SVGGElement)) return;
        const at = value === undefined || !d ? -1 : toPixel(d.span, d.length, value);
        if (value === undefined || !d || at < 0 || at > d.length) {
          line.style.display = "none";
          return;
        }
        line.style.display = "";
        line.setAttribute("transform", down ? `translate(0 ${at.toFixed(1)})` : `translate(${at.toFixed(1)} 0)`);
        const text = line.querySelector("text");
        if (text) text.textContent = ppm(value, d.nucleus === "1H" ? 3 : 2);
      };
      const { x, y } = latest.current;
      const first = x.nucleus ? cursor[x.nucleus] : undefined;
      // A second shift of the same nucleus comes from the vertical axis of a spectrum with a diagonal.
      const second = x.nucleus ? cursor[`${x.nucleus}'`] : undefined;
      const diagonal = y !== null && y.nucleus === x.nucleus;
      place(lines[0], x, first, false);
      place(lines[1], y, diagonal ? second : y?.nucleus ? cursor[y.nucleus] : undefined, true);
      place(lines[2], x, diagonal ? (mode === "mirrored" ? second : undefined) : second, false);
      place(lines[3], y, diagonal && mode === "mirrored" ? first : undefined, true);
    });
  }, [mode, shown]);
  if (mode === "off") return null;
  const vertical = (other: boolean) => (
    <g style={{ display: "none" }} data-other={other || undefined}>
      <path d={`M0 0V${y?.length ?? 4000}`} />
      <text x={4} y={other ? 26 : 12} />
    </g>
  );
  const horizontal = (other: boolean) => (
    <g style={{ display: "none" }} data-other={other || undefined}>
      <path d={`M0 0H${x.length}`} />
      <text x={x.length - 4} y={-4} textAnchor="end" />
    </g>
  );
  return (
    <g ref={group} className="crosshair" aria-hidden="true">
      {vertical(false)}
      {horizontal(false)}
      {vertical(true)}
      {horizontal(true)}
    </g>
  );
}
