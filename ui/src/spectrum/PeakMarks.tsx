/** Cross-peaks of a 2D spectrum. The kind of line tells what became of them. */
import { useMemo, useRef } from "react";
import { useAll } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Link } from "../generated/Link";
import type { Peak } from "../generated/Peak";
import { ppm, said, tr } from "../i18n";
import type { SpectrumData } from "./data";
import { arrive, moveSignal, openMenu, useMarking } from "./marking";
import { nearestTop2D } from "./place";
import { type Axis, fromPixel, type Span, toPixel } from "./scale";

export function PeakMarks({
  data,
  x,
  y,
  width,
  height,
  movable,
  onPick,
}: {
  data: SpectrumData;
  x: Span;
  y: Span;
  width: number;
  height: number;
  movable: boolean;
  onPick: ((peak: Peak, x: number, y: number) => void) | null;
}) {
  const moving = useMarking(s => s.moving);
  const peaks = useAll("peak");
  const links = useAll("link");
  const lit = useLit();
  const near = useHoverLit();
  const byPeak = useMemo(() => new Map(links.filter(l => l.peak).map(l => [l.peak as string, l])), [links]);
  return (
    <g className="peak-marks" data-movable={movable || undefined}>
      {peaks.map(peak => {
        if (peak.spectrum !== data.id) return null;
        const at = moving?.id === peak.id ? moving.at : peak.at;
        const px = toPixel(x, width, at[1] ?? 0);
        const py = toPixel(y, height, at[0] ?? 0);
        if (px < -8 || px > width + 8 || py < -8 || py > height + 8) return null;
        const link = byPeak.get(peak.id);
        return (
          <PeakMark
            key={peak.id}
            peak={peak}
            link={link ?? null}
            px={px}
            py={py}
            lit={lit.has(peak.id)}
            near={near.has(peak.id)}
            onPick={onPick ? () => onPick(peak, px, py) : null}
            onDrag={
              movable
                ? (mx, my, exactly) => {
                    const wanted: [number, number] = [fromPixel(y, height, my), fromPixel(x, width, mx)];
                    const reach = [Math.abs(y[1] - y[0]) * (6 / height), Math.abs(x[1] - x[0]) * (6 / width)] as const;
                    const axes = data.axes as unknown as [Axis, Axis];
                    moveSignal(peak.id, exactly ? wanted : nearestTop2D(data.values, axes, wanted, reach));
                  }
                : null
            }
          />
        );
      })}
    </g>
  );
}

function PeakMark({
  peak,
  link,
  px,
  py,
  lit,
  near,
  onPick,
  onDrag,
}: {
  peak: Peak;
  link: Link | null;
  px: number;
  py: number;
  lit: boolean;
  near: boolean;
  onPick: (() => void) | null;
  onDrag: ((x: number, y: number, exactly: boolean) => void) | null;
}) {
  const start = useRef<{ x: number; y: number; px: number; py: number; moved: boolean } | null>(null);
  const far = link?.reach && link.reach[1] > 3;
  const role = peak.role === "signal" || peak.role === "unsure" ? undefined : peak.role;
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the list beside the plot offers the same to the keyboard
    <g
      transform={`translate(${px.toFixed(1)} ${py.toFixed(1)})`}
      className="peak-mark"
      data-status={link?.status}
      data-far={far || undefined}
      data-role={role}
      data-lit={lit || undefined}
      data-near={near || undefined}
      onPointerDown={e => {
        if (e.button === 2) e.stopPropagation();
        if (e.button !== 0) return;
        e.stopPropagation();
        if (onPick) return;
        pick(peak.id, e.metaKey || e.ctrlKey ? "toggle" : "only");
        if (onDrag) {
          start.current = { x: e.clientX, y: e.clientY, px, py, moved: false };
          e.currentTarget.setPointerCapture(e.pointerId);
        }
      }}
      onPointerMove={e => {
        const s = start.current;
        if (!s || !onDrag) return;
        const [dx, dy] = [e.clientX - s.x, e.clientY - s.y];
        if (!s.moved && Math.hypot(dx, dy) < 4) return;
        s.moved = true;
        e.stopPropagation();
        onDrag(s.px + dx, s.py + dy, e.shiftKey);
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
      <title>{`${peak.at.map((v, i) => ppm(v, i === 0 ? 1 : 2)).join(" / ")}${peak.snr ? `, ${tr("peak.snr", { n: Math.round(peak.snr) })}` : ""}${peak.hint ? `, ${said(peak.hint)}` : ""}`}</title>
      <circle r="11" className="peak-reach" />
      <rect x="-6.5" y="-5.5" width="13" height="11" rx="5.5" className="peak-shape" />
      {link?.status === "rejected" || role ? <path d="M-6 5L6 -5" className="peak-shape" /> : null}
    </g>
  );
}
