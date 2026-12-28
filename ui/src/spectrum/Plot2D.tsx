/** A 2D spectrum with the matching 1D spectra along its edges. */
import { type KeyboardEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Link } from "../generated/Link";
import type { Peak } from "../generated/Peak";
import type { Spectrum } from "../generated/Spectrum";
import { ppm, tr } from "../i18n";
import { AxisLine, axisName } from "./AxisLine";
import { askHere } from "./ask";
import { setTraces, useBench } from "./bench";
import { Crosshair } from "./Crosshair";
import { type Colours, useColours } from "./colours";
import { Contours } from "./contours";
import { type SpectrumData, useSpectrumData } from "./data";
import { nearestTop2D } from "./place";
import { ReferenceHere } from "./ReferenceHere";
import { SliceTrace } from "./SliceTrace";
import { type Axis, fromPixel, indexAt, limited, type Span, toPixel, whole, zoomed } from "./scale";
import { drawTrace, largest } from "./trace";
import { type Handlers, usePointer } from "./usePointer";
import { useSize } from "./useSize";
import { keepSlice, look, lookAtAll, lookBack, moveCursor, movePlace, setLevel, useViews } from "./views";

const FACTOR = 1.35;

/** Where the contours start if nobody has chosen: low enough for weak correlations, above the noise. */
export function usualLevel(data: SpectrumData): number {
  const most = Math.max(data.high, -data.low) / (data.noise || 1);
  return Math.min(60, Math.max(7, most * 0.018));
}

/** Largest value of every column (or row), for an edge without a 1D spectrum of its own. */
function projection(data: SpectrumData, onto: "x" | "y"): Float32Array {
  const [width, height] = [data.matrix?.width ?? 0, data.matrix?.height ?? 0];
  const out = new Float32Array(onto === "x" ? width : height);
  for (let r = 0; r < height; r++) {
    for (let c = 0; c < width; c++) {
      const v = Math.abs(data.values[r * width + c] as number);
      const i = onto === "x" ? c : r;
      if (v > (out[i] as number)) out[i] = v;
    }
  }
  return out;
}

export function Plot2D({
  spectrum,
  data,
  companions,
}: {
  spectrum: Spectrum;
  data: SpectrumData;
  companions: readonly Spectrum[];
}) {
  const id = spectrum.id;
  const [yAxis, xAxis] = data.axes as unknown as [Axis, Axis];
  const seen = useViews(s => s.seen[id]);
  const x = seen?.x ?? whole(xAxis);
  const y = seen?.y ?? whole(yAxis);
  const level = useViews(s => s.level[id]) ?? usualLevel(data);
  const tool = useViews(s => s.tool);
  const kept = useViews(s => s.slice[id]);
  // While a phase is turned, the lines that matter stand below; the same tool chooses them.
  const phasing = useBench(s => s.id === id && s.recipe?.dims[s.dimension]?.magnitude === false);
  const slicing = !phasing && (tool === "slice" || kept !== undefined);
  const area = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, ratio } = useSize(area);
  const colours = useColours();
  const [contours, setContours] = useState<Contours | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [box, setBox] = useState<string | null>(null);

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    try {
      setContours(new Contours(element));
    } catch (error) {
      setFailure(String(error));
    }
  }, []);
  useEffect(() => {
    if (contours && data.matrix) {
      try {
        contours.load(data.matrix);
      } catch (error) {
        setFailure(String(error));
      }
    }
  }, [contours, data]);

  useLayoutEffect(() => {
    if (!contours || width === 0) return;
    const frame = requestAnimationFrame(() => {
      contours.draw(
        {
          left: indexAt(xAxis, x[0]),
          right: indexAt(xAxis, x[1]),
          top: indexAt(yAxis, y[0]),
          bottom: indexAt(yAxis, y[1]),
        },
        {
          base: Math.max(level * data.noise, 1e-30),
          factor: FACTOR,
          count: 28,
          positive: colours.positive,
          negative: colours.negative,
        },
        width,
        height,
        ratio,
      );
    });
    return () => cancelAnimationFrame(frame);
  });

  const set = useCallback(
    (nextX: Span, nextY: Span, remember: boolean) =>
      look(id, { x: limited(nextX, xAxis), y: limited(nextY, yAxis) }, remember),
    [id, xAxis, yAxis],
  );
  const handlers: Handlers = {
    zoom: (px, py, factor, axis) =>
      set(
        axis === "y" ? x : zoomed(x, fromPixel(x, width, Math.min(Math.max(px, 0), width)), factor, xAxis),
        axis === "x" ? y : zoomed(y, fromPixel(y, height, Math.min(Math.max(py, 0), height)), factor, yAxis),
        false,
      ),
    pan: (dx, dy) => {
      const mx = (-dx / width) * (x[1] - x[0]);
      const my = (-dy / height) * (y[1] - y[0]);
      set([x[0] + mx, x[1] + mx], [y[0] + my, y[1] + my], false);
    },
    intensity: factor => setLevel(id, level / factor),
    box: (a, b, zoom) => {
      const nextX: Span = [fromPixel(x, width, Math.min(a[0], b[0])), fromPixel(x, width, Math.max(a[0], b[0]))];
      const nextY: Span = [fromPixel(y, height, Math.min(a[1], b[1])), fromPixel(y, height, Math.max(a[1], b[1]))];
      if (tool === "peak" && !zoom) {
        const region: [number, number][] = [
          [nextY[0], nextY[1]],
          [nextX[0], nextX[1]],
        ];
        void attempt(run("peaks.pick", { spectrum: id, min_snr: Math.max(level, 3), region }));
      } else set(nextX, nextY, true);
    },
    click: (px, py, event) => {
      const at = [fromPixel(y, height, py), fromPixel(x, width, px)];
      if (tool === "peak") void attempt(run("peaks.add", { spectrum: id, at, snap: !event.shiftKey }));
      const reach = [Math.abs(y[1] - y[0]) * (10 / height), Math.abs(x[1] - x[0]) * (10 / width)] as const;
      const top = () => nearestTop2D(data.values, [yAxis, xAxis], at as [number, number], reach);
      if (tool === "reference") askHere({ kind: "reference", spectrum: id, at: top(), x: px, y: py });
      if (tool === "slice") {
        const { dimension, traces } = useBench.getState();
        if (phasing) setTraces([...traces, { along: dimension, at: top()[1 - dimension] ?? 0 }]);
        else keepSlice(id, [at[0] ?? 0, at[1] ?? 0]);
      }
    },
    move: (px, py) => {
      const next: Record<string, number> = {};
      if (xAxis.nucleus) next[xAxis.nucleus] = fromPixel(x, width, px);
      if (yAxis.nucleus && yAxis.nucleus !== xAxis.nucleus) next[yAxis.nucleus] = fromPixel(y, height, py);
      moveCursor(next);
      if (tool === "slice" && !kept) movePlace({ id, at: [fromPixel(y, height, py), fromPixel(x, width, px)] });
    },
    leave: () => {
      moveCursor({});
      movePlace(null);
    },
    back: () => lookBack(id),
  };
  const pointer = usePointer(area, handlers, setBox);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const step = e.shiftKey ? 0.4 : 0.12;
    const [w, h] = [x[1] - x[0], y[1] - y[0]];
    const actions: Record<string, () => void> = {
      ArrowLeft: () => set([x[0] - w * step, x[1] - w * step], y, false),
      ArrowRight: () => set([x[0] + w * step, x[1] + w * step], y, false),
      ArrowUp: () => set(x, [y[0] - h * step, y[1] - h * step], false),
      ArrowDown: () => set(x, [y[0] + h * step, y[1] + h * step], false),
      "+": () => setLevel(id, level / 1.25),
      "=": () => setLevel(id, level / 1.25),
      "-": () => setLevel(id, level * 1.25),
      f: () => lookAtAll(id),
      F: () => lookAtAll(id),
    };
    const action = actions[e.key];
    if (action) {
      e.preventDefault();
      action();
    }
  };

  const top =
    companions.find(s => s.axes.length === 1 && s.axes[0]?.nucleus === xAxis.nucleus && s.kind === "proton") ?? null;
  const left =
    companions.find(
      s => s.axes.length === 1 && s.axes[0]?.nucleus === yAxis.nucleus && (s.kind === "carbon" || s.kind === "proton"),
    ) ?? null;
  const [from, to] = box ? box.split(" ").map(p => p.split(",").map(Number) as [number, number]) : [null, null];
  return (
    <div className="plot plot-2d" data-slices={slicing || undefined}>
      {slicing ? (
        <>
          <SliceTrace id={id} data={data} edge="top" span={x} length={width} kept={kept ?? null} />
          <SliceTrace id={id} data={data} edge="left" span={y} length={height} kept={kept ?? null} />
        </>
      ) : null}
      <EdgeTrace
        spectrum={top}
        data={data}
        axis={xAxis}
        span={x}
        length={width}
        edge="top"
        colours={colours}
        ratio={ratio}
      />
      <EdgeTrace
        spectrum={left}
        data={data}
        axis={yAxis}
        span={y}
        length={height}
        edge="left"
        colours={colours}
        ratio={ratio}
      />
      <div
        ref={area}
        className="plot-area"
        data-tool={tool}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: a spectrum is operated with the keyboard
        tabIndex={0}
        role="application"
        aria-label={`${spectrum.label}, ${axisName(yAxis.nucleus, "ppm")} ${ppm(y[0], 1)} – ${ppm(y[1], 1)}, ${axisName(xAxis.nucleus, "ppm")} ${ppm(x[0])} – ${ppm(x[1])}`}
        onKeyDown={onKeyDown}
        {...pointer}
      >
        <canvas ref={canvas} aria-hidden="true" />
        {failure ? <p className="empty attention">{failure}</p> : null}
        <svg className="overlay" width={width} height={height} aria-hidden="true">
          <AtomLines xAxis={xAxis} yAxis={yAxis} x={x} y={y} width={width} height={height} />
          {kept && slicing ? (
            <g className="bench-lines">
              <path d={`M0 ${toPixel(y, height, kept[0]).toFixed(1)}H${width}`} />
              <path d={`M${toPixel(x, width, kept[1]).toFixed(1)} 0V${height}`} />
            </g>
          ) : null}
          <BenchLines id={id} x={x} y={y} width={width} height={height} />
          <PeakMarks spectrum={spectrum} x={x} y={y} width={width} height={height} />
          <Crosshair
            x={{ nucleus: xAxis.nucleus, span: x, length: width }}
            y={{ nucleus: yAxis.nucleus, span: y, length: height }}
          />
          {from && to ? (
            <rect
              className="zoom-box"
              x={Math.min(from[0], to[0])}
              y={Math.min(from[1], to[1])}
              width={Math.abs(to[0] - from[0])}
              height={Math.abs(to[1] - from[1])}
            />
          ) : null}
        </svg>
        <ReferenceHere spectrum={spectrum} />
      </div>
      <div className="plot-right">
        <AxisLine span={y} length={height} side="right" name={axisName(yAxis.nucleus, "ppm")} />
      </div>
      <div className="plot-bottom">
        <AxisLine span={x} length={width} side="bottom" name={axisName(xAxis.nucleus, "ppm")} />
      </div>
    </div>
  );
}

function EdgeTrace({
  spectrum,
  data,
  axis,
  span,
  length,
  edge,
  colours,
  ratio,
}: {
  spectrum: Spectrum | null;
  data: SpectrumData;
  axis: Axis;
  span: Span;
  length: number;
  edge: "top" | "left";
  colours: Colours;
  ratio: number;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const own = useSpectrumData(spectrum);
  const projected = useMemo(
    () => (spectrum ? null : projection(data, edge === "top" ? "x" : "y")),
    [spectrum, data, edge],
  );
  const depth = edge === "top" ? 64 : 52;
  useLayoutEffect(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || length === 0) return;
    const [w, h] = edge === "top" ? [length, depth] : [depth, length];
    element.width = Math.round(w * ratio);
    element.height = Math.round(h * ratio);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, w, h);
    const values = own.data?.values ?? projected;
    const along = own.data ? (own.data.axes[0] as Axis) : axis;
    if (!values) return;
    const most = largest(values, along, span);
    context.strokeStyle = colours.sea;
    context.lineWidth = 1;
    context.lineJoin = "round";
    drawTrace(
      context,
      values,
      along,
      span,
      { width: w, height: h, vertical: edge === "left" },
      most > 0 ? (depth - 9) / most : 0,
      3,
    );
  });
  return (
    <canvas
      ref={canvas}
      className={`edge-${edge}`}
      style={edge === "top" ? { width: length, height: depth } : { width: depth, height: length }}
      aria-hidden="true"
    />
  );
}

/** Where the lines run that are looked at while a phase is turned. */
function BenchLines({ id, x, y, width, height }: { id: string; x: Span; y: Span; width: number; height: number }) {
  const traces = useBench(s => (s.id === id ? s.traces : null));
  const dimension = useBench(s => s.dimension);
  return (
    <g className="bench-lines">
      {traces
        ?.filter(t => t.along === dimension)
        .map(t => {
          const at = t.along === 1 ? toPixel(y, height, t.at) : toPixel(x, width, t.at);
          return (
            <path key={t.at} d={t.along === 1 ? `M0 ${at.toFixed(1)}H${width}` : `M${at.toFixed(1)} 0V${height}`} />
          );
        })}
    </g>
  );
}

/** Shifts of the chosen atoms as lines across the spectrum: where their correlations have to lie. */
function AtomLines({
  xAxis,
  yAxis,
  x,
  y,
  width,
  height,
}: {
  xAxis: Axis;
  yAxis: Axis;
  x: Span;
  y: Span;
  width: number;
  height: number;
}) {
  const atoms = useAll("atom");
  const lit = useLit();
  const near = useHoverLit();
  const lines: { key: string; d: string; lit: boolean }[] = [];
  const add = (atom: Atom, value: number, vertical: boolean) => {
    const at = vertical ? toPixel(x, width, value) : toPixel(y, height, value);
    if (at < 0 || at > (vertical ? width : height)) return;
    lines.push({
      key: `${atom.id} ${vertical} ${value}`,
      d: vertical ? `M${at.toFixed(1)} 0V${height}` : `M0 ${at.toFixed(1)}H${width}`,
      lit: lit.has(atom.id),
    });
  };
  for (const atom of atoms) {
    if (!lit.has(atom.id) && !near.has(atom.id)) continue;
    if (xAxis.nucleus === "1H") for (const s of atom.proton_shifts) add(atom, s, true);
    if (yAxis.nucleus === "1H") for (const s of atom.proton_shifts) add(atom, s, false);
    if (yAxis.nucleus === "13C" && atom.element === "C" && atom.shift !== null) add(atom, atom.shift, false);
  }
  return (
    <g className="atom-lines">
      {lines.map(l => (
        <path key={l.key} d={l.d} data-lit={l.lit || undefined} />
      ))}
    </g>
  );
}

function PeakMarks({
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
  const peaks = useAll("peak");
  const links = useAll("link");
  const lit = useLit();
  const near = useHoverLit();
  const byPeak = useMemo(() => new Map(links.filter(l => l.peak).map(l => [l.peak as string, l])), [links]);
  return (
    <g className="peak-marks">
      {peaks.map(peak => {
        if (peak.spectrum !== spectrum.id) return null;
        const px = toPixel(x, width, peak.at[1] ?? 0);
        const py = toPixel(y, height, peak.at[0] ?? 0);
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
}: {
  peak: Peak;
  link: Link | null;
  px: number;
  py: number;
  lit: boolean;
  near: boolean;
}) {
  const far = link?.reach && link.reach[1] > 3;
  const role = peak.role === "signal" || peak.role === "unsure" ? undefined : peak.role;
  return (
    <g
      transform={`translate(${px.toFixed(1)} ${py.toFixed(1)})`}
      className="peak-mark"
      data-status={link?.status}
      data-far={far || undefined}
      data-role={role}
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
      <title>{`${peak.at.map((v, i) => ppm(v, i === 0 ? 1 : 2)).join(" / ")}${peak.snr ? `, ${tr("peak.snr", { n: Math.round(peak.snr) })}` : ""}`}</title>
      <circle r="11" className="peak-reach" />
      <rect x="-6.5" y="-5.5" width="13" height="11" rx="5.5" className="peak-shape" />
      {link?.status === "rejected" || role ? <path d="M-6 5L6 -5" className="peak-shape" /> : null}
    </g>
  );
}
