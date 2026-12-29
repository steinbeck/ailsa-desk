/** A 1D spectrum with everything that is marked in it. */
import { type KeyboardEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { run } from "../core/client";
import { fillHeight, useGaze } from "../core/gaze";
import { moment } from "../core/measure";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import { pick } from "../core/selection";
import type { Peak } from "../generated/Peak";
import type { Range } from "../generated/Range";
import type { Spectrum } from "../generated/Spectrum";
import { ppm } from "../i18n";
import { AssignHere, assign, chosenAtom } from "./AssignHere";
import { AtomLines } from "./AtomLines";
import { AxisLine, axisName } from "./AxisLine";
import { askHere } from "./ask";
import { Crosshair } from "./Crosshair";
import { useColours } from "./colours";
import type { SpectrumData } from "./data";
import { GazeFrame } from "./GazeFrame";
import { INTEGRAL_ROOM, Integrals } from "./Integrals";
import { coveredBy } from "./integral";
import { common, type Layer, STROKES, tellingNames } from "./layers";
import { Measure, type Stretch } from "./Measure";
import {
  arriveSoon,
  chosenIn,
  moveSignal,
  openMenu,
  pickSignals,
  removeChosen,
  stayWhereItWas,
  USUAL_THRESHOLD,
  useMarking,
} from "./marking";
import { AIM, digitsOf, drawPoints, fitted, isNmr, reachOf, shareBelow, topNear, usualThreshold } from "./other";
import { PeakLabels } from "./PeakLabels";
import { Pivot } from "./Pivot";
import type { Place } from "./place";
import { ReferenceHere } from "./ReferenceHere";
import { RegionMark, RegionWords } from "./RegionHere";
import { useRegion } from "./region";
import { type Axis, fromPixel, limited, type Span, toPixel, whole, zoomed } from "./scale";
import { Threshold } from "./Threshold";
import { drawTrace, largest } from "./trace";
import { type Handlers, usePointer } from "./usePointer";
import { useSize } from "./useSize";
import { look, lookBack, moveCursor, setLevel, useViews, useZoomBy } from "./views";

/** Free height above the lines in every slot of a stack, for the name. */
const SLOT_ROOM = 16;

export function Plot1D({
  spectrum,
  data,
  others = [],
  stacked = false,
  viewKey = spectrum.id,
  preview = false,
}: {
  /** The spectrum the tools act on. */
  spectrum: Spectrum;
  data: SpectrumData;
  /** Further spectra on the same axis. */
  others?: readonly Layer[];
  /** One above the other instead of on top of each other; the one the tools act on lies uppermost. */
  stacked?: boolean;
  /** Under which name the visible part is kept, so that all of them move together. */
  viewKey?: string;
  /** Settings are being tried out: signals may point down any moment, so the zero line stays put. */
  preview?: boolean;
}) {
  const id = spectrum.id;
  const axis = data.axes[0] as Axis;
  const frame = useMemo(() => common([axis, ...others.map(o => o.data.axes[0] as Axis)]), [axis, others]);
  const seen = useViews(s => s.seen[viewKey]);
  const x = seen?.x ?? whole(frame);
  const gain = useViews(s => s.level[id]) ?? 1;
  const tool = useViews(s => s.tool);
  const allRanges = useAll("range");
  const ranges = useMemo(() => allRanges.filter(r => r.spectrum === id), [allRanges, id]);
  const names = tellingNames([spectrum, ...others.map(o => o.spectrum)], useAll("source"));
  const area = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height: full, ratio } = useSize(area);
  const colours = useColours();
  const [box, setBox] = useState<string | null>(null);
  const [stretch, setStretch] = useState<Stretch | null>(null);
  // Another part, another tool: the measured distance no longer means anything.
  // biome-ignore lint/correctness/useExhaustiveDependencies: they are the reason, not used
  useEffect(() => setStretch(null), [seen, tool]);
  const nmr = isNmr(data);
  const gaze = useGaze(s => (s.gaze?.spectrum === id ? s.gaze : null));
  // The AI gets a section with its highest line filling the picture; whoever follows it sees the same.
  useEffect(() => {
    const span = gaze?.region?.[0];
    const most = span && nmr ? largest(data.values, axis, span) : 0;
    if (most > 0) fillHeight(id, Math.max(1, data.high / most));
  }, [gaze, data, axis, nmr, id]);
  const digits = digitsOf(data);
  // Room for the numbers above the lines and, with negative signals, below zero.
  const size = digits === 4 ? 58 : 38;
  const room = size + 20;
  // Stacked, each spectrum has a slot of its own, and all slots leave the same height for the lines. Everything marked
  // belongs to the uppermost, which gets the room for the numbers in addition.
  const extra = stacked ? room - SLOT_ROOM : 0;
  const slot = (full - extra) / (stacked ? others.length + 1 : 1);
  const height = slot + extra;
  const numbers = ranges.length > 0 || tool === "integral" || tool === "multiplet" ? INTEGRAL_ROOM : 0;
  const depth = Math.max(slot * (preview && nmr ? 0.3 : shareBelow(data)), numbers);
  const { base, scale } = fitted(data, height, room, depth, gain, preview || undefined);
  // How much of the height above zero the highest signal of each spectrum fills; the rest is room for names and numbers. A
  // saved picture has less such room and needs it to cut off the same lines.
  const fills = [
    (height - room - depth) / (height - depth),
    ...others.map(o => {
      if (!stacked) return (height - room - depth) / (height - depth);
      const below = Math.max(slot * shareBelow(o.data), numbers);
      return (slot - SLOT_ROOM - below) / (slot - below);
    }),
  ];
  const [left, right] = x;
  const place: Place = useMemo(
    () => ({ x: [left, right], width, height, base, scale }),
    [left, right, width, height, base, scale],
  );

  useLayoutEffect(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || width === 0) return;
    const frame = requestAnimationFrame(() => {
      const [w, h] = [Math.round(width * ratio), Math.round(full * ratio)];
      if (element.width !== w || element.height !== h) {
        element.width = w;
        element.height = h;
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, full);
      context.lineWidth = 1.1;
      context.lineJoin = "round";
      const draw = (layer: SpectrumData, tall: number, at: { base: number; scale: number }) => {
        if (layer.x) drawPoints(context, layer, place.x, width, tall, at.scale, at.base);
        else {
          const own = layer.axes[0] as Axis;
          drawTrace(context, layer.values, own, place.x, { width, height: tall }, at.scale, tall - at.base);
        }
      };
      others.forEach((other, i) => {
        const tall = stacked ? slot : height;
        const below = stacked ? Math.max(slot * shareBelow(other.data), numbers) : depth;
        context.save();
        context.translate(0, stacked ? height + slot * i : 0);
        context.beginPath();
        context.rect(0, 0, width, tall);
        context.clip();
        context.strokeStyle = colours.soft;
        context.setLineDash([...(STROKES[(i + 1) % STROKES.length] ?? [])]);
        draw(other.data, tall, fitted(other.data, tall, stacked ? SLOT_ROOM : room, below, gain));
        context.restore();
      });
      context.strokeStyle = colours.sea;
      draw(data, height, place);
      moment(`drawn ${id}`);
    });
    return () => cancelAnimationFrame(frame);
  });

  const set = (next: Span, remember: boolean) => look(viewKey, { x: limited(next, frame), y: null }, remember);
  const top = (px: number, reach: number) => topNear(data, fromPixel(x, width, px), reachOf(x, width, reach));
  const ask = (signal: Peak | Range, at: number, px: number, py = 60) => {
    const atom = chosenAtom();
    if (atom) {
      void assign(signal.id, [atom], true);
      return;
    }
    pick(signal.id);
    askHere({ kind: "assign", spectrum: id, signal: signal.id, at: [at], x: px, y: py });
  };
  const analyse = async (range: string) => {
    if (await attempt(run("ranges.analyse", { range }))) pick(range);
  };
  useZoomBy(viewKey, factor => set(zoomed(x, (x[0] + x[1]) / 2, factor, frame), true));
  const handlers: Handlers = {
    flat: true,
    zoom: (px, _py, factor) =>
      set(zoomed(x, fromPixel(x, width, Math.min(Math.max(px, 0), width)), factor, frame), false),
    pan: dx => {
      const m = (-dx / width) * (x[1] - x[0]);
      set([x[0] + m, x[1] + m], false);
    },
    intensity: factor => setLevel(id, gain * factor),
    box: (a, b, zoom) => {
      const next: Span = [fromPixel(x, width, Math.min(a[0], b[0])), fromPixel(x, width, Math.max(a[0], b[0]))];
      if (zoom) set(next, true);
      else if (tool === "peak") {
        // The lower edge of the box is the threshold, as in other programs.
        const value = (place.base - (data.down ? Math.min(a[1], b[1]) : Math.max(a[1], b[1]))) / scale - data.offset;
        const snr = Math.max(3, Math.abs(value) / (data.noise || 1));
        void attempt(run("peaks.pick", { spectrum: id, min_snr: snr, region: [[next[0], next[1]]] }));
      } else if (tool === "integral" || tool === "multiplet") {
        // The signal may have its integral already. Its limits move then; a second one would count its protons twice.
        const known = tool === "multiplet" ? coveredBy(ranges, next[0], next[1]) : undefined;
        const work = known
          ? run("ranges.set", { range: known.id, from: next[0], to: next[1] })
          : run("ranges.add", { spectrum: id, from: next[0], to: next[1] });
        void attempt(work).then(done => {
          const made = known?.id ?? done?.created[0];
          if (!done || !made) return;
          if (tool === "multiplet") void analyse(made);
          else pick(made);
        });
      } else set(next, true);
    },
    click: (px, py, event) => {
      setStretch(null);
      if (tool === "reference") {
        const at = top(px, 12);
        askHere({ kind: "reference", spectrum: id, at: [at], x: toPixel(x, width, at), y: py });
      }
      if (tool === "peak")
        // What a person can aim at decides how far to look: a pixel may cover sixty points of the spectrum.
        void attempt(
          run(
            "peaks.add",
            nmr || event.shiftKey
              ? {
                  spectrum: id,
                  at: [fromPixel(x, width, px)],
                  snap: !event.shiftKey,
                  reach: [reachOf(x, width, AIM)],
                }
              : { spectrum: id, at: [top(px, 8)], snap: false },
          ),
        );
    },
    measure: (a, b) => setStretch([a, b]),
    move: px => moveCursor(axis.nucleus ? { [axis.nucleus]: fromPixel(x, width, px) } : {}),
    leave: () => moveCursor({}),
    mayBeDouble: () => tool !== "zoom" && (useViews.getState().back[viewKey]?.length ?? 0) > 0,
    back: () => lookBack(viewKey),
  };
  // Only signals are looked for above a height; the box for them hangs from the edge the lines point to.
  const asked = useMarking(s => s.threshold[id]);
  const level = (asked ?? usualThreshold(data, USUAL_THRESHOLD)) * data.noise;
  const region = useRegion({
    view: viewKey,
    area,
    handlers,
    size: [width, height],
    extent: tool === "peak" ? { is: "level", edge: data.down ? height : 0 } : { is: "stretch" },
    low: tool === "peak" ? place.base - (data.offset + (data.down ? -level : level)) * scale : height / 2,
    drawBox: setBox,
  });
  const pointer = usePointer(area, handlers, setBox, `${x} ${width}`);
  const peaks = useAll("peak");
  const onKeyDown = (e: KeyboardEvent) => {
    if (region.onKey(e)) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const step = (x[1] - x[0]) * (e.shiftKey ? 0.4 : 0.12);
    // In the signal tool the arrows push the chosen signal; everywhere else they move the view.
    const chosen = tool === "peak" ? chosenIn(id).peaks : [];
    const pushed = chosen.length === 1 ? peaks.find(p => p.id === chosen[0]) : undefined;
    const push = (direction: number) => {
      if (!pushed) return false;
      const now = useMarking.getState().moving;
      const from = (now?.id === pushed.id ? now.at[0] : pushed.at[0]) ?? 0;
      moveSignal(pushed.id, [from + ((x[1] - x[0]) / width) * direction * (e.shiftKey ? 10 : 1)]);
      arriveSoon();
      return true;
    };
    const actions: Record<string, () => void> = {
      ArrowLeft: () => push(-1) || set([x[0] - step, x[1] - step], false),
      ArrowRight: () => push(1) || set([x[0] + step, x[1] + step], false),
      ArrowUp: () => setLevel(id, gain * 1.25),
      ArrowDown: () => setLevel(id, gain / 1.25),
      "+": () => setLevel(id, gain * 1.25),
      "=": () => setLevel(id, gain * 1.25),
      "-": () => setLevel(id, gain / 1.25),
      Delete: () => void removeChosen(id),
      Backspace: () => void removeChosen(id),
      Enter: () => {
        if (tool === "peak")
          void pickSignals(id, useMarking.getState().threshold[id] ?? usualThreshold(data, USUAL_THRESHOLD));
      },
      ContextMenu: () => {
        const { peaks: ids } = chosenIn(id);
        const at = area.current?.getBoundingClientRect();
        const first = peaks.find(p => p.id === ids[0]);
        if (at && first) openMenu(ids, at.left + toPixel(x, width, first.at[0] ?? 0), at.top + 50);
      },
    };
    if (e.key === "Escape") setStretch(null);
    if (e.key === "Escape" && stayWhereItWas()) {
      e.stopPropagation();
      return;
    }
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
        data-fills={fills.map(f => Math.min(1, Math.max(0.05, f)).toFixed(3)).join(" ")}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: a spectrum is operated with the keyboard
        tabIndex={0}
        role="application"
        aria-label={`${spectrum.label}, ${ppm(x[0], 1)} – ${ppm(x[1], 1)} ${axisName(null, axis.unit)}`}
        onKeyDown={onKeyDown}
        onBlur={region.stop}
        {...pointer}
      >
        <canvas ref={canvas} aria-hidden="true" />
        <svg className="overlay" width={width} height={full} aria-hidden="true">
          {stacked
            ? others.map((o, i) => (
                <g
                  key={o.spectrum.id}
                  className="slot-name"
                  transform={`translate(0 ${(height + slot * i).toFixed(1)})`}
                >
                  <path d={`M0 0H${width}`} />
                  <text x={6} y={15}>
                    {names.get(o.spectrum.id)}
                  </text>
                </g>
              ))
            : null}
          <AtomLines x={{ axis, span: x, length: width }} y={null} height={full} />
          <Integrals
            id={id}
            data={data}
            place={place}
            movable={tool === "integral" || tool === "multiplet"}
            onPick={
              tool === "assign"
                ? (range, at) => ask(range, (range.from + range.to) / 2, at, place.base)
                : tool === "multiplet"
                  ? range => void analyse(range.id)
                  : null
            }
          />
          {tool === "peak" ? <Threshold id={id} data={data} place={place} /> : null}
          <PeakLabels
            id={id}
            data={data}
            place={place}
            digits={digits}
            size={size}
            movable={tool === "peak"}
            onPick={
              tool === "assign"
                ? (peak, at) => ask(peak, peak.at[0] ?? 0, at)
                : tool === "reference"
                  ? (peak, at) => askHere({ kind: "reference", spectrum: id, at: peak.at, x: at, y: 60 })
                  : null
            }
          />
          <Pivot spectrum={id} dimension={0} axis={axis} span={x} length={width} height={height} />
          <Crosshair x={{ nucleus: axis.nucleus, span: x, length: width }} y={null} />
          <GazeFrame id={id} x={x} y={null} width={width} height={full} />
          <RegionMark choosing={region.choosing} width={width} height={full} plane={tool === "peak"} />
          {stretch ? (
            <Measure
              stretch={stretch}
              x={{ axis: { ...axis, mhz: data.axes[0]?.mhz ?? null }, span: x, length: width }}
              y={null}
            />
          ) : null}
          {from && to ? (
            <rect
              className="zoom-box"
              x={Math.min(from[0], to[0])}
              y={tool === "peak" ? Math.min(from[1], to[1]) : 0}
              width={Math.abs(to[0] - from[0])}
              height={tool === "peak" ? Math.abs(to[1] - from[1]) : full}
            />
          ) : null}
        </svg>
        <RegionWords choosing={region.choosing} x={{ axis, span: x, length: width }} y={null} />
        <ReferenceHere spectrum={spectrum} />
        <AssignHere spectrum={spectrum} />
      </div>
      <div className="plot-bottom">
        <AxisLine span={x} length={width} side="bottom" name={axisName(axis.nucleus, axis.unit)} />
      </div>
    </div>
  );
}
