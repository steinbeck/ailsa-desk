/** A 2D spectrum with the matching 1D spectra along its edges. */
import { type KeyboardEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Spectrum } from "../generated/Spectrum";
import { ppm } from "../i18n";
import { AssignHere } from "./AssignHere";
import { AxisLine, axisName } from "./AxisLine";
import { askHere } from "./ask";
import { setTraces, useBench } from "./bench";
import { Crosshair } from "./Crosshair";
import { type Colours, useColours } from "./colours";
import { type SpectrumData, useSpectrumData } from "./data";
import { GazeFrame } from "./GazeFrame";
import type { Layer } from "./layers";
import { usualLevel } from "./level";
import { Map2D } from "./Map2D";
import { Measure, type Stretch } from "./Measure";
import { arriveSoon, chosenIn, moveSignal, openMenu, removeChosen, stayWhereItWas, useMarking } from "./marking";
import { AIM, reachOf } from "./other";
import { PeakMarks } from "./PeakMarks";
import { nearestTop2D } from "./place";
import { RealResolution } from "./RealResolution";
import { ReferenceHere } from "./ReferenceHere";
import { RegionMark, RegionWords } from "./RegionHere";
import { useRegion } from "./region";
import { SliceTrace } from "./SliceTrace";
import { type Axis, fromPixel, indexAt, limited, type Span, toPixel, valueAt, whole, zoomed } from "./scale";
import { drawTrace, largest } from "./trace";
import { type Handlers, usePointer } from "./usePointer";
import { useSize } from "./useSize";
import { keepSlice, look, lookBack, moveCursor, movePlace, setLevel, setTraceGain, useViews, useZoomBy } from "./views";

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
  under = null,
  viewKey = spectrum.id,
}: {
  spectrum: Spectrum;
  data: SpectrumData;
  companions: readonly Spectrum[];
  /** Another spectrum with the same axes, drawn as pale areas below this one. */
  under?: Layer | null;
  /** Under which name the visible part is kept, so that both move together. */
  viewKey?: string;
}) {
  const id = spectrum.id;
  const [yAxis, xAxis] = data.axes as unknown as [Axis, Axis];
  const seen = useViews(s => s.seen[viewKey]);
  const x = seen?.x ?? whole(xAxis);
  const y = seen?.y ?? whole(yAxis);
  const level = useViews(s => s.level[id]) ?? usualLevel(data);
  const tool = useViews(s => s.tool);
  const kept = useViews(s => s.slice[id]);
  // While a phase is turned, the lines that matter stand below; the same tool chooses them.
  const phasing = useBench(s => s.id === id && s.recipe?.dims[s.dimension]?.magnitude === false);
  const slicing = !phasing && (tool === "slice" || kept !== undefined);
  const area = useRef<HTMLDivElement>(null);
  const { width, height, ratio } = useSize(area);
  const colours = useColours();
  const [box, setBox] = useState<string | null>(null);
  const [stretch, setStretch] = useState<Stretch | null>(null);
  // Another part, another tool: the measured distance no longer means anything.
  // biome-ignore lint/correctness/useExhaustiveDependencies: they are the reason, not used
  useEffect(() => setStretch(null), [seen, tool]);

  const set = useCallback(
    (nextX: Span, nextY: Span, remember: boolean) =>
      look(viewKey, { x: limited(nextX, xAxis), y: limited(nextY, yAxis) }, remember),
    [viewKey, xAxis, yAxis],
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
    trace: (edge, factor) => setTraceGain(id, edge, factor),
    measure: (a, b) => setStretch([a, b]),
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
      setStretch(null);
      const at = [fromPixel(y, height, py), fromPixel(x, width, px)];
      const reach = [reachOf(y, height, AIM), reachOf(x, width, AIM)] as const;
      if (tool === "peak")
        void attempt(run("peaks.add", { spectrum: id, at, snap: !event.shiftKey, reach: [...reach] }));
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
      const diagonal = yAxis.nucleus === xAxis.nucleus;
      if (yAxis.nucleus) next[diagonal ? `${yAxis.nucleus}'` : yAxis.nucleus] = fromPixel(y, height, py);
      moveCursor(next);
      if (tool === "slice" && !kept) movePlace({ id, at: [fromPixel(y, height, py), fromPixel(x, width, px)] });
    },
    leave: () => {
      moveCursor({});
      movePlace(null);
    },
    mayBeDouble: () => tool !== "zoom" && (useViews.getState().back[viewKey]?.length ?? 0) > 0,
    back: () => lookBack(viewKey),
  };
  useZoomBy(viewKey, factor =>
    set(zoomed(x, (x[0] + x[1]) / 2, factor, xAxis), zoomed(y, (y[0] + y[1]) / 2, factor, yAxis), true),
  );
  const region = useRegion({
    view: viewKey,
    area,
    handlers,
    size: [width, height],
    extent: { is: "plane" },
    low: height / 2,
    drawBox: setBox,
  });
  const pointer = usePointer(area, handlers, setBox, `${x} ${y} ${width} ${height}`);

  const peaks = useAll("peak");
  const onKeyDown = (e: KeyboardEvent) => {
    if (region.onKey(e)) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const step = e.shiftKey ? 0.4 : 0.12;
    const [w, h] = [x[1] - x[0], y[1] - y[0]];
    // In the signal tool the arrows push the chosen signal; everywhere else they move the view.
    const push = (right: number, down: number) => {
      const chosen = tool === "peak" ? chosenIn(id).peaks : [];
      const pushed = chosen.length === 1 ? peaks.find(p => p.id === chosen[0]) : undefined;
      if (!pushed) return false;
      const now = useMarking.getState().moving;
      const [a = 0, b = 0] = now?.id === pushed.id ? now.at : pushed.at;
      const by = e.shiftKey ? 10 : 1;
      moveSignal(pushed.id, [a + (h / height) * down * by, b + (w / width) * right * by]);
      arriveSoon();
      return true;
    };
    if (e.key === "Escape") setStretch(null);
    if (e.key === "Escape" && stayWhereItWas()) {
      e.stopPropagation();
      return;
    }
    // In the slice tool Enter keeps the middle, the arrows go from row to row and from column to column.
    const slide = (right: number, down: number) => {
      if (tool !== "slice" || !kept) return false;
      const next = (axis: Axis, at: number, by: number) => valueAt(axis, Math.round(indexAt(axis, at)) + by);
      const many = e.shiftKey ? 10 : 1;
      const turn = (axis: Axis, span: Span) => (axis.step > 0 === span[1] > span[0] ? many : -many);
      keepSlice(id, [next(yAxis, kept[0], down * turn(yAxis, y)), next(xAxis, kept[1], right * turn(xAxis, x))]);
      return true;
    };
    const actions: Record<string, () => void> = {
      Enter: () => {
        if (tool === "slice" && !kept) keepSlice(id, [(y[0] + y[1]) / 2, (x[0] + x[1]) / 2]);
      },
      ArrowLeft: () => push(-1, 0) || slide(-1, 0) || set([x[0] - w * step, x[1] - w * step], y, false),
      ArrowRight: () => push(1, 0) || slide(1, 0) || set([x[0] + w * step, x[1] + w * step], y, false),
      ArrowUp: () => push(0, -1) || slide(0, -1) || set(x, [y[0] - h * step, y[1] - h * step], false),
      ArrowDown: () => push(0, 1) || slide(0, 1) || set(x, [y[0] + h * step, y[1] + h * step], false),
      Delete: () => void removeChosen(id),
      Backspace: () => void removeChosen(id),
      ContextMenu: () => {
        const { peaks: ids } = chosenIn(id);
        const box = area.current?.getBoundingClientRect();
        const first = peaks.find(p => p.id === ids[0]);
        if (box && first)
          openMenu(ids, box.left + toPixel(x, width, first.at[1] ?? 0), box.top + toPixel(y, height, first.at[0] ?? 0));
      },
      "+": () => setLevel(id, level / 1.25),
      "=": () => setLevel(id, level / 1.25),
      "-": () => setLevel(id, level * 1.25),
    };
    const action = actions[e.key];
    if (action) {
      e.preventDefault();
      action();
    }
  };

  const top = edgeFor(spectrum, companions, xAxis.nucleus, ["proton"]);
  const left = edgeFor(spectrum, companions, yAxis.nucleus, ["carbon", "proton"]);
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
        aria-label={`${spectrum.label}, ${axisName(yAxis.nucleus, yAxis.unit)} ${ppm(y[0], 1)} – ${ppm(y[1], 1)}, ${axisName(xAxis.nucleus, xAxis.unit)} ${ppm(x[0])} – ${ppm(x[1])}`}
        onKeyDown={onKeyDown}
        onBlur={region.stop}
        {...pointer}
      >
        {under ? <Map2D layer={under} x={x} y={y} width={width} height={height} ratio={ratio} areas /> : null}
        <Map2D layer={{ spectrum, data }} x={x} y={y} width={width} height={height} ratio={ratio} />
        <svg className="overlay" width={width} height={height} aria-hidden="true">
          <AtomLines xAxis={xAxis} yAxis={yAxis} x={x} y={y} width={width} height={height} />
          {kept && slicing ? (
            <g className="bench-lines">
              <path d={`M0 ${toPixel(y, height, kept[0]).toFixed(1)}H${width}`} />
              <path d={`M${toPixel(x, width, kept[1]).toFixed(1)} 0V${height}`} />
            </g>
          ) : null}
          <BenchLines id={id} x={x} y={y} width={width} height={height} />
          <PeakMarks
            data={data}
            x={x}
            y={y}
            width={width}
            height={height}
            movable={tool === "peak"}
            onPick={
              tool === "assign"
                ? (peak, px, py) =>
                    askHere({ kind: "assign", spectrum: id, signal: peak.id, at: peak.at, x: px, y: py })
                : tool === "reference"
                  ? (peak, px, py) => askHere({ kind: "reference", spectrum: id, at: peak.at, x: px, y: py })
                  : null
            }
          />
          <Crosshair
            x={{ nucleus: xAxis.nucleus, span: x, length: width }}
            y={{ nucleus: yAxis.nucleus, span: y, length: height }}
          />
          <RealResolution spectrum={spectrum} x={x} y={y} width={width} height={height} />
          <GazeFrame id={id} x={x} y={y} width={width} height={height} />
          <RegionMark choosing={region.choosing} width={width} height={height} plane />
          {stretch ? (
            <Measure
              stretch={stretch}
              x={{ axis: { ...xAxis, mhz: data.axes[1]?.mhz ?? null }, span: x, length: width }}
              y={{ axis: { ...yAxis, mhz: data.axes[0]?.mhz ?? null }, span: y, length: height }}
            />
          ) : null}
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
        <RegionWords
          choosing={region.choosing}
          x={{ axis: xAxis, span: x, length: width }}
          y={{ axis: yAxis, span: y, length: height }}
        />
        <ReferenceHere spectrum={spectrum} />
        <AssignHere spectrum={spectrum} />
      </div>
      <div className="plot-right">
        <AxisLine span={y} length={height} side="right" name={axisName(yAxis.nucleus, yAxis.unit)} />
      </div>
      <div className="plot-bottom">
        <AxisLine span={x} length={width} side="bottom" name={axisName(xAxis.nucleus, xAxis.unit)} />
      </div>
    </div>
  );
}

/** The 1D spectrum that belongs along an edge; one of the same measurement series before one of another sample. */
function edgeFor(
  spectrum: Spectrum,
  companions: readonly Spectrum[],
  nucleus: string | null,
  kinds: readonly Spectrum["kind"][],
): Spectrum | null {
  const fitting = companions.filter(
    s => s.axes.length === 1 && s.axes[0]?.nucleus === nucleus && kinds.includes(s.kind) && s.axes[0].unit === "ppm",
  );
  return fitting.find(s => s.source === spectrum.source) ?? fitting[0] ?? null;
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
  const gain = useViews(s => s.traceGain[`${data.id} ${edge}`]) ?? 1;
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
      most > 0 ? ((depth - 9) / most) * gain : 0,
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
