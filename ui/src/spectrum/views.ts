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
  tool: Tool;
}

export type Tool = "zoom" | "peak" | "slice";

export const useViews = create<ViewState>(() => ({ seen: {}, back: {}, level: {}, shown: [], tool: "zoom" }));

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
    if (!beside) return { shown: [id] };
    return { shown: s.shown.includes(id) ? s.shown.filter(x => x !== id) : [...s.shown, id].slice(-4) };
  });
}

export function setTool(tool: Tool): void {
  useViews.setState({ tool });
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
