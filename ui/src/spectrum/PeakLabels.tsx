/** Numbers above the lines of a 1D spectrum, moved apart where lines are close. */
import { useMemo, useRef } from "react";
import { useAll } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Peak } from "../generated/Peak";
import { ppm } from "../i18n";
import type { SpectrumData } from "./data";
import { arrive, moveSignal, openMenu, useMarking } from "./marking";
import { pointAt, topNear } from "./other";
import type { Place } from "./place";
import { fromPixel, toPixel } from "./scale";
import { spread } from "./spread";

export function PeakLabels({
  id,
  data,
  place,
  digits,
  size,
  movable,
  onPick,
}: {
  id: string;
  data: SpectrumData;
  place: Place;
  digits: number;
  /** Length of the longest number in pixels. */
  size: number;
  /** Signals can be dragged to another place. */
  movable: boolean;
  /** Something other than choosing it happens when a signal is clicked. */
  onPick: ((peak: Peak, x: number) => void) | null;
}) {
  const all = useAll("peak");
  const lit = useLit();
  const near = useHoverLit();
  const moving = useMarking(s => s.moving);
  const { x, width, base, scale } = place;
  const peaks = useMemo(() => all.filter(p => p.spectrum === id), [all, id]);
  const visible = peaks
    .map(peak => {
      const ppmAt = (moving?.id === peak.id ? moving.at[0] : peak.at[0]) ?? 0;
      return { peak, ppmAt, at: toPixel(x, width, ppmAt) };
    })
    .filter(p => p.at >= 0 && p.at <= width)
    .sort((a, b) => a.at - b.at);
  // Where there is no room for all numbers the strongest signals keep theirs; the others keep their mark.
  const named = strongest(
    visible.map(({ peak }) => ({
      id: peak.id,
      weight: Math.abs(peak.height) * (lit.has(peak.id) ? 1e9 : peak.role === "signal" ? 1 : 1e-3),
    })),
    Math.floor((width - 12) / 13),
  );
  const labelled = visible.filter(p => named.has(p.peak.id));
  const spots = spread(
    labelled.map(p => p.at),
    13,
    width,
  );
  const places = new Map(labelled.map((p, i) => [p.peak.id, spots[i] ?? p.at]));
  return (
    <g className="peak-labels" data-movable={movable || undefined}>
      {visible.map(({ peak, ppmAt, at }) => {
        // The height in the picture, not the recorded one: a preview may show another version.
        const value = data.values[pointAt(data, ppmAt)] ?? peak.height;
        return (
          <PeakLabel
            key={peak.id}
            peak={peak}
            at={at}
            label={places.get(peak.id) ?? null}
            tip={Math.max(size + 10, base - value * scale)}
            down={value < 0 || data.down}
            size={size}
            text={ppm(ppmAt, digits)}
            lit={lit.has(peak.id)}
            near={near.has(peak.id)}
            moving={moving?.id === peak.id}
            onDrag={
              movable
                ? (px, exactly) => {
                    const wanted = fromPixel(x, width, Math.min(width, Math.max(0, px)));
                    const reach = Math.abs(x[1] - x[0]) * (7 / width);
                    moveSignal(peak.id, [exactly ? wanted : topNear(data, wanted, reach)]);
                  }
                : null
            }
            onPick={onPick ? () => onPick(peak, at) : null}
          />
        );
      })}
    </g>
  );
}

function PeakLabel({
  peak,
  at,
  label,
  tip,
  down,
  size,
  text,
  lit,
  near,
  moving,
  onDrag,
  onPick,
}: {
  peak: Peak;
  at: number;
  /** Where its number stands, if there is room for it. */
  label: number | null;
  tip: number;
  down: boolean;
  size: number;
  text: string;
  lit: boolean;
  near: boolean;
  moving: boolean;
  onDrag: ((x: number, exactly: boolean) => void) | null;
  onPick: (() => void) | null;
}) {
  const start = useRef<{ x: number; at: number; moved: boolean } | null>(null);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the list beside the plot offers the same to the keyboard
    <g
      className="peak-label"
      data-role={peak.role}
      data-lit={lit || undefined}
      data-near={near || undefined}
      data-moving={moving || undefined}
      onPointerDown={e => {
        if (e.button === 2) e.stopPropagation();
        if (e.button !== 0) return;
        e.stopPropagation();
        if (onPick) return;
        pick(peak.id, e.metaKey || e.ctrlKey ? "toggle" : "only");
        if (onDrag) {
          start.current = { x: e.clientX, at, moved: false };
          e.currentTarget.setPointerCapture(e.pointerId);
        }
      }}
      onPointerMove={e => {
        const s = start.current;
        if (!s || !onDrag) return;
        if (!s.moved && Math.abs(e.clientX - s.x) < 4) return;
        s.moved = true;
        e.stopPropagation();
        onDrag(s.at + e.clientX - s.x, e.shiftKey);
      }}
      onPointerUp={e => {
        const s = start.current;
        start.current = null;
        if (!s?.moved) return;
        e.stopPropagation();
        void arrive();
      }}
      onClick={() => onPick?.()}
      onContextMenu={e => {
        e.preventDefault();
        e.stopPropagation();
        if (!lit) pick(peak.id);
        openMenu([peak.id], e.clientX, e.clientY);
      }}
      onPointerEnter={() => hover(peak.id)}
      onPointerLeave={() => hover(null)}
    >
      {label === null ? (
        <path d={`M${at.toFixed(1)} ${size + 7}v5`} />
      ) : (
        <>
          <path
            d={`M${label.toFixed(1)} ${size + 2}v4L${at.toFixed(1)} ${size + 12}${down ? "" : `V${Math.min(tip - 2, size + 16).toFixed(1)}`}`}
          />
          <rect x={(label - 6).toFixed(1)} y={0} width={12} height={size + 4} className="peak-label-reach" />
          <text transform={`translate(${(label + 4).toFixed(1)} ${size}) rotate(-90)`}>{text}</text>
        </>
      )}
    </g>
  );
}

function strongest(list: readonly { id: string; weight: number }[], most: number): ReadonlySet<string> {
  const chosen = list.length <= most ? list : [...list].sort((a, b) => b.weight - a.weight).slice(0, Math.max(0, most));
  return new Set(chosen.map(p => p.id));
}
