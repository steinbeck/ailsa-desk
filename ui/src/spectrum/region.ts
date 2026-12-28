/**
 * A place or a region in a spectrum, chosen with the keys: what drag and click do, for whoever has no mouse under the hand.
 * What becomes of it is up to the tool, exactly as with the mouse.
 */
import { type KeyboardEvent, type RefObject, useCallback, useEffect, useRef, useState } from "react";
import type { Handlers } from "./usePointer";

type Point = readonly [number, number];

/** In pixels of the picture, so that one press is the same distance at every magnification. */
export interface Choosing {
  at: Point;
  /** The first corner, once it is set. */
  from: Point | null;
}

type Press = Pick<KeyboardEvent, "key" | "shiftKey" | "altKey">;

/** Pixels for one press; with Shift for large ways, with Alt for the last bit. */
const STEP = { usual: 5, far: 50, fine: 1 };
/** Nearer than this both corners are the same place, and it is a click. */
const SAME = 3;

/**
 * How much of a place counts. `plane`: both directions. `stretch`: only along the axis; up and down stay what they are, the
 * intensity. `level`: a stretch and one height, the box hangs from the edge given with it.
 */
export type Extent = { is: "plane" } | { is: "stretch" } | { is: "level"; edge: number };

/** What a key does to the choice: another choice, `take`, `stop`, or null if it means nothing here. */
export function press(now: Choosing, key: Press, size: Point, extent: Extent): Choosing | "take" | "stop" | null {
  const far = key.altKey ? STEP.fine : key.shiftKey ? STEP.far : STEP.usual;
  const by = (right: number, down: number): Choosing => ({
    ...now,
    at: [
      Math.min(size[0], Math.max(0, now.at[0] + right * far)),
      Math.min(size[1], Math.max(0, now.at[1] + down * far)),
    ],
  });
  switch (key.key) {
    case "ArrowLeft":
      return by(-1, 0);
    case "ArrowRight":
      return by(1, 0);
    case "ArrowUp":
      return extent.is === "stretch" ? null : by(0, -1);
    case "ArrowDown":
      return extent.is === "stretch" ? null : by(0, 1);
    case "Enter":
    case " ":
      if (now.from) return "take";
      return { at: now.at, from: extent.is === "level" ? [now.at[0], extent.edge] : now.at };
    case "Escape":
      return "stop";
    default:
      return null;
  }
}

/** Both corners at one place. In a 1D spectrum that is one place on the axis, whatever the height. */
export const isPoint = ({ at, from }: Choosing, extent: Extent): boolean =>
  !from || (Math.abs(at[0] - from[0]) < SAME && (extent.is !== "plane" || Math.abs(at[1] - from[1]) < SAME));

/** Plots on the stage, by the name of their view. */
const plots = new Map<string, () => void>();

/** Begins to choose in a plot; false if it is not on the stage. */
export function chooseIn(view: string): boolean {
  const begin = plots.get(view);
  begin?.();
  return begin !== undefined;
}

export function useRegion({
  view,
  area,
  handlers,
  size,
  extent,
  low,
  drawBox,
}: {
  view: string;
  area: RefObject<HTMLElement | null>;
  handlers: Handlers;
  size: Point;
  extent: Extent;
  /** Height at which it begins. */
  low: number;
  drawBox: (box: string | null) => void;
}) {
  const [choosing, setChoosing] = useState<Choosing | null>(null);
  const latest = useRef({ handlers, size, extent, low, drawBox });
  latest.current = { handlers, size, extent, low, drawBox };
  const last = useRef<Point | null>(null);
  const show = useCallback((next: Choosing | null) => {
    const { handlers, drawBox } = latest.current;
    setChoosing(next);
    drawBox(next?.from ? `${next.from.join()} ${next.at.join()}` : null);
    if (next) {
      last.current = next.at;
      handlers.move(...(next.at as [number, number]));
    } else handlers.leave();
  }, []);
  useEffect(() => {
    plots.set(view, () => {
      const { size, low, extent } = latest.current;
      area.current?.focus();
      // Where it ended last time. A height belongs to the tool in hand, so that one begins anew.
      const [x, before] = last.current ?? [size[0] / 2, low];
      const y = extent.is === "plane" ? before : low;
      show({ at: [Math.min(x, size[0]), Math.min(y, size[1])], from: null });
    });
    return () => void plots.delete(view);
  }, [view, area, show]);
  return {
    choosing,
    stop: () => {
      if (choosing) show(null);
    },
    /** True if the key was meant for this. */
    onKey: (e: KeyboardEvent): boolean => {
      if (!choosing || e.metaKey || e.ctrlKey) return false;
      const next = press(choosing, e, size, extent);
      if (next === null) return false;
      e.preventDefault();
      // Esc and Enter mean something to the spectrum and to the window as well.
      e.stopPropagation();
      if (typeof next === "object") {
        show(next);
        return true;
      }
      show(null);
      if (next === "stop" || !choosing.from) return true;
      const [at, from] = [choosing.at, choosing.from].map(p => [p[0], p[1]] as [number, number]) as [
        [number, number],
        [number, number],
      ];
      if (isPoint(choosing, extent)) handlers.click(...at, { shiftKey: false });
      else handlers.box(from, at, false);
      return true;
    },
  };
}
