/** What is visible of each spectrum, how to get back, and the crosshair that all spectra share. */
import { create } from "zustand";
import type { Span } from "./scale";

export interface Seen {
  x: Span;
  /** Second axis of a 2D spectrum. */
  y: Span | null;
}

interface ViewState {
  /** By spectrum. */
  seen: Readonly<Record<string, Seen>>;
  /** Earlier views, newest last. */
  back: Readonly<Record<string, readonly Seen[]>>;
  /** Lowest contour (2D) as a multiple of the noise; magnification of the intensity (1D). */
  level: Readonly<Record<string, number>>;
  /** Spectra on the stage, in order. */
  shown: readonly string[];
  /** The one touched last; the panel beside the plots is about it. */
  active: string | null;
  tool: Tool;
  panel: Panel | null;
  /** Row and column kept beside the 1D spectra, as positions on the vertical and the horizontal axis. */
  slice: Readonly<Record<string, readonly [number, number]>>;
}

export type Tool = "zoom" | "peak" | "integral" | "multiplet" | "reference" | "assign" | "slice";
/** What the panel beside the plots shows. */
export type Panel = "signals" | "integrals" | "process";

export const useViews = create<ViewState>(() => ({
  seen: {},
  back: {},
  level: {},
  shown: [],
  active: null,
  tool: "zoom",
  panel: null,
  slice: {},
}));

export function look(id: string, seen: Seen, remember = true): void {
  useViews.setState(s => {
    const before = s.seen[id];
    const back = remember && before ? { ...s.back, [id]: [...(s.back[id] ?? []), before].slice(-40) } : s.back;
    return { seen: { ...s.seen, [id]: seen }, back };
  });
}

/** One zoom step back; everything if there is none. */
export function lookBack(id: string): void {
  useViews.setState(s => {
    const back = s.back[id] ?? [];
    const last = back.at(-1);
    if (!last) {
      const { [id]: _, ...seen } = s.seen;
      return { seen };
    }
    return { seen: { ...s.seen, [id]: last }, back: { ...s.back, [id]: back.slice(0, -1) } };
  });
}

export function lookAtAll(id: string): void {
  useViews.setState(s => {
    const before = s.seen[id];
    if (!before) return s;
    const { [id]: _, ...seen } = s.seen;
    return { seen, back: { ...s.back, [id]: [...(s.back[id] ?? []), before].slice(-40) } };
  });
}

export function setLevel(id: string, level: number): void {
  useViews.setState(s => ({ level: { ...s.level, [id]: Math.min(1e6, Math.max(level, 0.01)) } }));
}

export function show(id: string, beside: boolean): void {
  useViews.setState(s => {
    if (!beside) return { shown: [id], active: id };
    const shown = s.shown.includes(id) ? s.shown.filter(x => x !== id) : [...s.shown, id].slice(-4);
    return { shown, active: shown.includes(id) ? id : (shown.at(-1) ?? null) };
  });
}

export function keepSlice(id: string, at: readonly [number, number] | null): void {
  useViews.setState(s => {
    const { [id]: _, ...slice } = s.slice;
    return { slice: at ? { ...slice, [id]: at } : slice };
  });
}

export function activate(id: string): void {
  if (useViews.getState().active !== id) useViews.setState({ active: id });
}

/** Takes a tool; the open panel turns to what the tool works on. */
export function setTool(tool: Tool): void {
  const about: Partial<Record<Tool, Panel>> = { peak: "signals", integral: "integrals", multiplet: "integrals" };
  useViews.setState(s => ({ tool, panel: s.panel && about[tool] ? about[tool] : s.panel }));
}

export function openPanel(panel: Panel | null): void {
  useViews.setState({ panel });
}

/** Shift under the pointer for each nucleus. Not part of any render: the lines are moved directly. */
type Cursor = Readonly<Record<string, number>>;
let cursor: Cursor = {};
const watchers = new Set<(cursor: Cursor) => void>();

export function moveCursor(next: Cursor): void {
  cursor = next;
  for (const watcher of watchers) watcher(cursor);
}

export function watchCursor(watcher: (cursor: Cursor) => void): () => void {
  watchers.add(watcher);
  watcher(cursor);
  return () => watchers.delete(watcher);
}

/** Position of the pointer in one 2D spectrum, vertical axis first; for what follows it without a render. */
type Pointed = { id: string; at: readonly [number, number] } | null;
let pointed: Pointed = null;
const placeWatchers = new Set<(place: Pointed) => void>();

export function movePlace(next: Pointed): void {
  pointed = next;
  for (const watcher of placeWatchers) watcher(next);
}

export function watchPlace(id: string, watcher: (at: readonly [number, number] | null) => void): () => void {
  const own = (p: Pointed) => watcher(p?.id === id ? p.at : null);
  placeWatchers.add(own);
  own(pointed);
  return () => placeWatchers.delete(own);
}
