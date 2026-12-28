/** A 1D spectrum with its peaks. */
import { type KeyboardEvent, useLayoutEffect, useMemo, useRef, useState } from "react";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Peak } from "../generated/Peak";
import type { Spectrum } from "../generated/Spectrum";
import { ppm } from "../i18n";
import { AxisLine, axisName } from "./AxisLine";
import { askHere } from "./ask";
import { Crosshair } from "./Crosshair";
import { useColours } from "./colours";
import type { SpectrumData } from "./data";
import { Pivot } from "./Pivot";
import { nearestTop } from "./place";
import { ReferenceHere } from "./ReferenceHere";
import { type Axis, fromPixel, limited, type Span, toPixel, whole, zoomed } from "./scale";
import { drawTrace } from "./trace";
import { usePointer } from "./usePointer";
import { useSize } from "./useSize";
import { look, lookAtAll, lookBack, moveCursor, setLevel, useViews } from "./views";

export function Plot1D({
  spectrum,
  data,
  preview = false,
}: {
  spectrum: Spectrum;
  data: SpectrumData;
  /** Settings are being tried out: signals may point down any moment, so the zero line stays put. */
  preview?: boolean;
}) {
  const id = spectrum.id;
  const axis = data.axes[0] as Axis;
  const seen = useViews(s => s.seen[id]);
  const x = seen?.x ?? whole(axis);
  const gain = useViews(s => s.level[id]) ?? 1;
  const tool = useViews(s => s.tool);
  const area = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, ratio } = useSize(area);
  const colours = useColours();
  const [box, setBox] = useState<string | null>(null);
  // Room for the numbers above the lines and, with negative signals, below zero.
  const room = 58;
  const depth = preview ? 0.3 : data.low < -0.12 * data.high ? 0.5 : 0.05;
  const zero = height * depth;
  const scale = ((height - zero - room) / Math.max(data.high, -data.low * (depth > 0.1 ? 1 : 0), 1e-30)) * gain;

  useLayoutEffect(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || width === 0) return;
    const frame = requestAnimationFrame(() => {
      const [w, h] = [Math.round(width * ratio), Math.round(height * ratio)];
      if (element.width !== w || element.height !== h) {
        element.width = w;
        element.height = h;
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);
      context.strokeStyle = colours.sea;
      context.lineWidth = 1.1;
      context.lineJoin = "round";
      drawTrace(context, data.values, axis, x, { width, height }, scale, zero);
    });
    return () => cancelAnimationFrame(frame);
  });

  const set = (next: Span, remember: boolean) => look(id, { x: limited(next, axis), y: null }, remember);
  const pointer = usePointer(
    area,
    {
      zoom: (px, _py, factor) =>
        set(zoomed(x, fromPixel(x, width, Math.min(Math.max(px, 0), width)), factor, axis), false),
      pan: dx => {
        const m = (-dx / width) * (x[1] - x[0]);
        set([x[0] + m, x[1] + m], false);
      },
      intensity: factor => setLevel(id, gain * factor),
      box: (a, b, zoom) => {
        const next: Span = [fromPixel(x, width, Math.min(a[0], b[0])), fromPixel(x, width, Math.max(a[0], b[0]))];
        if (tool === "peak" && !zoom) {
          // The lower edge of the box is the threshold, as in other programs.
          const value = (height - zero - Math.max(a[1], b[1])) / scale;
          const snr = Math.max(3, Math.abs(value) / (data.noise || 1));
          void attempt(run("peaks.pick", { spectrum: id, min_snr: snr, region: [[next[0], next[1]]] }));
        } else set(next, true);
      },
      click: (px, py, event) => {
        if (tool === "reference") {
          const reach = Math.abs(x[1] - x[0]) * (12 / width);
          const at = nearestTop(data.values, axis, fromPixel(x, width, px), reach);
          askHere({ kind: "reference", spectrum: id, at: [at], x: toPixel(x, width, at), y: py });
        }
        if (tool === "peak")
          void attempt(run("peaks.add", { spectrum: id, at: [fromPixel(x, width, px)], snap: !event.shiftKey }));
      },
      move: px => moveCursor(axis.nucleus ? { [axis.nucleus]: fromPixel(x, width, px) } : {}),
      leave: () => moveCursor({}),
      back: () => lookBack(id),
    },
    setBox,
  );
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const step = (x[1] - x[0]) * (e.shiftKey ? 0.4 : 0.12);
    const actions: Record<string, () => void> = {
      ArrowLeft: () => set([x[0] - step, x[1] - step], false),
      ArrowRight: () => set([x[0] + step, x[1] + step], false),
      ArrowUp: () => setLevel(id, gain * 1.25),
      ArrowDown: () => setLevel(id, gain / 1.25),
      "+": () => setLevel(id, gain * 1.25),
      "=": () => setLevel(id, gain * 1.25),
      "-": () => setLevel(id, gain / 1.25),
      f: () => lookAtAll(id),
      F: () => lookAtAll(id),
    };
    const action = actions[e.key];
    if (action) {
      e.preventDefault();
      action();
    }
  };
  const [from, to] = box ? box.split(" ").map(p => p.split(",").map(Number) as [number, number]) : [null, null];
  return (
    <div className="plot plot-1d">
      <div
        ref={area}
        className="plot-area"
        data-tool={tool}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: a spectrum is operated with the keyboard
        tabIndex={0}
        role="application"
        aria-label={`${spectrum.label}, ${ppm(x[0], 1)} – ${ppm(x[1], 1)} ${axis.unit}`}
        onKeyDown={onKeyDown}
        {...pointer}
      >
        <canvas ref={canvas} aria-hidden="true" />
        <svg className="overlay" width={width} height={height} aria-hidden="true">
          <PeakLabels
            spectrum={spectrum}
            x={x}
            width={width}
            base={height - zero}
            scale={scale}
            digits={axis.nucleus === "1H" ? 2 : 1}
          />
          <Pivot spectrum={id} dimension={0} axis={axis} span={x} length={width} height={height} />
          <Crosshair x={{ nucleus: axis.nucleus, span: x, length: width }} y={null} />
          {from && to ? (
            <rect
              className="zoom-box"
              x={Math.min(from[0], to[0])}
              y={0}
              width={Math.abs(to[0] - from[0])}
              height={height}
            />
          ) : null}
        </svg>
        <ReferenceHere spectrum={spectrum} />
      </div>
      <div className="plot-bottom">
        <AxisLine span={x} length={width} side="bottom" name={axisName(axis.nucleus, axis.unit)} />
      </div>
    </div>
  );
}

/** Numbers above the lines, moved apart where lines are close. */
function PeakLabels({
  spectrum,
  x,
  width,
  base,
  scale,
  digits,
}: {
  spectrum: Spectrum;
  x: Span;
  width: number;
  base: number;
  scale: number;
  digits: number;
}) {
  const all = useAll("peak");
  const lit = useLit();
  const near = useHoverLit();
  const peaks = useMemo(
    () => all.filter(p => p.spectrum === spectrum.id).sort((a, b) => (b.at[0] ?? 0) - (a.at[0] ?? 0)),
    [all, spectrum.id],
  );
  const visible = peaks
    .map(peak => ({ peak, at: toPixel(x, width, peak.at[0] ?? 0) }))
    .filter(p => p.at >= 0 && p.at <= width)
    .sort((a, b) => a.at - b.at);
  const places = spread(
    visible.map(p => p.at),
    13,
    width,
  );
  return (
    <g className="peak-labels">
      {visible.map(({ peak, at }, i) => (
        <PeakLabel
          key={peak.id}
          peak={peak}
          at={at}
          label={places[i] ?? at}
          tip={Math.max(48, base - peak.height * scale)}
          digits={digits}
          lit={lit.has(peak.id)}
          near={near.has(peak.id)}
        />
      ))}
    </g>
  );
}

function PeakLabel({
  peak,
  at,
  label,
  tip,
  digits,
  lit,
  near,
}: {
  peak: Peak;
  at: number;
  label: number;
  tip: number;
  digits: number;
  lit: boolean;
  near: boolean;
}) {
  const down = peak.height < 0;
  return (
    <g
      className="peak-label"
      data-role={peak.role}
      data-lit={lit || undefined}
      data-near={near || undefined}
      onPointerDown={e => {
        if (e.button !== 0) return;
        e.stopPropagation();
        pick(peak.id, e.metaKey || e.ctrlKey ? "toggle" : "only");
      }}
      onPointerEnter={() => hover(peak.id)}
      onPointerLeave={() => hover(null)}
    >
      <path d={`M${label.toFixed(1)} 40V44L${at.toFixed(1)} 50${down ? "" : `V${Math.min(tip - 2, 54).toFixed(1)}`}`} />
      <text transform={`translate(${(label + 4).toFixed(1)} 38) rotate(-90)`}>{ppm(peak.at[0] ?? 0, digits)}</text>
    </g>
  );
}

/** Moves positions apart until none are closer than `gap`, keeping their order and staying near where they belong. */
export function spread(positions: readonly number[], gap: number, length: number): number[] {
  const groups: { sum: number; count: number }[] = [];
  for (const p of positions) {
    groups.push({ sum: p, count: 1 });
    for (;;) {
      const [b, a] = [groups.at(-1), groups.at(-2)];
      if (!a || !b) break;
      const endOfA = a.sum / a.count + ((a.count - 1) * gap) / 2;
      const startOfB = b.sum / b.count - ((b.count - 1) * gap) / 2;
      if (startOfB - endOfA >= gap) break;
      groups.splice(-2, 2, { sum: a.sum + b.sum, count: a.count + b.count });
    }
  }
  return groups.flatMap(g => {
    const width = (g.count - 1) * gap;
    const start = Math.min(Math.max(g.sum / g.count - width / 2, 6), Math.max(6, length - width - 6));
    return Array.from({ length: g.count }, (_, i) => start + i * gap);
  });
}
