/** Integrals of a 1D spectrum: the running area above the lines, limits, number of protons and multiplet below them. */
import { useMemo, useRef, useState } from "react";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Range } from "../generated/Range";
import { said, useT } from "../i18n";
import type { SpectrumData } from "./data";
import { multipletName, protonsOf, runningArea } from "./integral";
import type { Place } from "./place";
import { fromPixel, toPixel } from "./scale";

/** Room below the zero line for the numbers. */
export const INTEGRAL_ROOM = 46;

export function Integrals({
  id,
  data,
  place,
  movable,
  onPick,
}: {
  id: string;
  data: SpectrumData;
  place: Place;
  /** The limits can be dragged. */
  movable: boolean;
  onPick: ((range: Range, x: number) => void) | null;
}) {
  const all = useAll("range");
  const ranges = useMemo(() => all.filter(r => r.spectrum === id), [all, id]);
  const lit = useLit();
  const near = useHoverLit();
  const { x, width } = place;
  const largest = Math.max(...ranges.map(r => r.area), 1e-30);
  const t = useT();
  const written = roomFor(ranges, place, lit, r => (r.multiplet ? multipletName(r.multiplet, t) : ""));
  return (
    <g className="integrals" data-movable={movable || undefined}>
      {ranges.map(range => {
        const [a, b] = [toPixel(x, width, range.from), toPixel(x, width, range.to)];
        if (Math.max(a, b) < 0 || Math.min(a, b) > width) return null;
        return (
          <Integral
            key={range.id}
            range={range}
            data={data}
            place={place}
            tallest={largest}
            protons={written.has(range.id) ? protonsOf(range, ranges) : null}
            lit={lit.has(range.id)}
            near={near.has(range.id)}
            movable={movable}
            onPick={onPick}
          />
        );
      })}
    </g>
  );
}

function Integral({
  range,
  data,
  place,
  tallest,
  protons,
  lit,
  near,
  movable,
  onPick,
}: {
  range: Range;
  data: SpectrumData;
  place: Place;
  tallest: number;
  /** None where there is no room for it. */
  protons: string | null;
  lit: boolean;
  near: boolean;
  movable: boolean;
  onPick: ((range: Range, x: number) => void) | null;
}) {
  const t = useT();
  const { x, width, base, scale } = place;
  const [limits, setLimits] = useState<[number, number] | null>(null);
  const [from, to] = limits ?? [range.from, range.to];
  const [a, b] = [toPixel(x, width, from), toPixel(x, width, to)];
  const middle = Math.min(width - 14, Math.max(14, (a + b) / 2));
  const group = useRef<SVGGElement>(null);
  const curve = useMemo(
    () => runningArea(data, range, place, (place.base * 0.5) / tallest),
    [data, range, place, tallest],
  );
  const edge = (which: 0 | 1) => ({
    onPointerDown: (e: React.PointerEvent<SVGElement>) => {
      if (e.button !== 0) return;
      e.stopPropagation();
      e.currentTarget.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: React.PointerEvent<SVGElement>) => {
      const box = group.current?.ownerSVGElement?.getBoundingClientRect();
      if (!box || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
      e.stopPropagation();
      const value = fromPixel(x, width, e.clientX - box.left);
      setLimits(which === 0 ? [value, to] : [from, value]);
    },
    onPointerUp: async (e: React.PointerEvent<SVGElement>) => {
      e.stopPropagation();
      if (!limits) return;
      await attempt(run("ranges.set", { range: range.id, from: limits[0], to: limits[1] }));
      setLimits(null);
    },
  });
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the list beside the plot offers the same to the keyboard
    <g
      ref={group}
      className="integral"
      data-lit={lit || undefined}
      data-near={near || undefined}
      onPointerEnter={() => hover(range.id)}
      onPointerLeave={() => hover(null)}
      onClick={() => onPick?.(range, middle)}
      onPointerDown={e => {
        if (e.button !== 0) return;
        e.stopPropagation();
        if (!onPick) pick(range.id, e.metaKey || e.ctrlKey ? "toggle" : "only");
      }}
    >
      {range.multiplet?.note ? <title>{said(range.multiplet.note)}</title> : null}
      {limits ? null : <path className="integral-curve" d={curve} />}
      {range.line && !limits ? (
        <path
          className="integral-line"
          d={`M${a.toFixed(1)} ${(base - range.line[0] * scale).toFixed(1)}L${b.toFixed(1)} ${(base - range.line[1] * scale).toFixed(1)}`}
        />
      ) : null}
      <path className="integral-limits" d={`M${a.toFixed(1)} ${base + 3}v5H${b.toFixed(1)}v-5`} />
      <rect
        className="integral-reach"
        x={Math.min(a, b) - 4}
        y={base + 2}
        width={Math.abs(b - a) + 8}
        height={INTEGRAL_ROOM - 4}
      />
      {protons ? (
        <text x={middle} y={base + 22} textAnchor="middle">
          {protons}
        </text>
      ) : null}
      {protons && range.multiplet ? (
        <text x={middle} y={base + 36} textAnchor="middle" className="integral-multiplet">
          {multipletName(range.multiplet, t)}
        </text>
      ) : null}
      {movable ? (
        <>
          <rect className="integral-edge" x={a - 5} y={base - 14} width={10} height={24} {...edge(0)} />
          <rect className="integral-edge" x={b - 5} y={base - 14} width={10} height={24} {...edge(1)} />
          <path className="integral-grips" d={`M${a.toFixed(1)} ${base - 10}v20M${b.toFixed(1)} ${base - 10}v20`} />
        </>
      ) : null}
    </g>
  );
}

/** Integrals whose numbers fit without touching: the chosen ones and the largest first. */
function roomFor(
  ranges: readonly Range[],
  place: Place,
  lit: ReadonlySet<string>,
  name: (range: Range) => string,
): ReadonlySet<string> {
  const taken: [number, number][] = [];
  const written = new Set<string>();
  const weight = (r: Range) => (lit.has(r.id) ? 1e30 : r.area);
  for (const r of [...ranges].sort((a, b) => weight(b) - weight(a))) {
    const middle = toPixel(place.x, place.width, (r.from + r.to) / 2);
    const letters = Math.max(6, name(r).length);
    const [a, b] = [middle - letters * 3.2, middle + letters * 3.2];
    if (taken.some(([p, q]) => a < q && b > p)) continue;
    taken.push([a, b]);
    written.add(r.id);
  }
  return written;
}
