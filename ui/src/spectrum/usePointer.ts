/** Wheel, trackpad, drag and keys on a spectrum, as `docs/dev/interaction.md` says. */
import { type PointerEvent as ReactPointerEvent, type RefObject, useEffect, useRef } from "react";
import { usePreferences } from "../core/preferences";
import { shell } from "../core/transport";
import { glides, turned } from "./wheel";

export interface Handlers {
  /** Up and down is the height and no place: a 1D spectrum. */
  flat?: boolean;
  /** Zoom around a point given in pixels; `axis` limits it to one axis. */
  zoom(x: number, y: number, factor: number, axis: "both" | "x" | "y"): void;
  /** Move the visible part by pixels. */
  pan(dx: number, dy: number, done: boolean): void;
  /** Intensity or contour level; more than 1 shows weaker signals. */
  intensity(factor: number): void;
  /** Height of the 1D spectrum along an edge. */
  trace?(edge: "top" | "left", factor: number): void;
  /** Distance from one place to another, drawn with Alt; null when it is over. */
  measure(from: [number, number], to: [number, number]): void;
  /** Rectangle drawn with the left button, in pixels. */
  box(from: [number, number], to: [number, number], zoom: boolean): void;
  click(x: number, y: number, event: { shiftKey: boolean }): void;
  /** Whether a double-click means something here. A click then waits a moment, or its first half would already have acted. */
  mayBeDouble(): boolean;
  move(x: number, y: number): void;
  leave(): void;
  back(): void;
}

/** Events of one turn follow each other faster than this. */
const ONE_TURN = 160;

/** How long a click waits for a second one, in ms. Most double-clicks are faster; a slower one still goes back. */
const DOUBLE = 280;

/** Place of the drawing without the border around it. */
export function inside(element: HTMLElement): { left: number; top: number; width: number; height: number } {
  const box = element.getBoundingClientRect();
  return {
    left: box.left + element.clientLeft,
    top: box.top + element.clientTop,
    width: element.clientWidth,
    height: element.clientHeight,
  };
}

export function usePointer(
  area: RefObject<HTMLElement | null>,
  handlers: Handlers,
  drawBox: (box: string | null) => void,
  /** What is shown, as text. When it changes, another place lies under the pointer, though the pointer rests. */
  shown: string,
) {
  const latest = useRef(handlers);
  latest.current = handlers;
  const over = useRef<[number, number] | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `shown` says when
  useEffect(() => {
    if (over.current) latest.current.move(...over.current);
  }, [shown]);
  const space = useRef(false);

  useEffect(() => {
    // The axes and edges around the area answer as well.
    const element = area.current?.parentElement;
    if (!element) return;
    // What a turn was taken for at its beginning it stays, else a map would jump in the middle of a glide.
    let last = { at: Number.NEGATIVE_INFINITY, glide: false };
    const onWheel = (e: WheelEvent) => {
      const box = area.current && inside(area.current);
      if (!box) return;
      e.preventDefault();
      const [x, y] = [e.clientX - box.left, e.clientY - box.top];
      const unit = e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1;
      const [dx, dy] = [e.deltaX * unit, e.deltaY * unit];
      const zoom = (axis: "both" | "x" | "y") =>
        latest.current.zoom(x, y, Math.exp(dy * (Math.abs(dy) < 30 ? 0.012 : 0.0022)), axis);
      const pinched = e.ctrlKey || e.metaKey;
      const like = usePreferences.getState().wheel;
      const stronger = Math.exp(-turned(e) * 0.0021);
      const flat = latest.current.flat === true;
      // Pinching comes as whole notches and says nothing about what follows.
      if (!pinched)
        last = {
          at: e.timeStamp,
          glide: e.timeStamp - last.at < ONE_TURN ? last.glide : glides(e, shell.zoom?.() ?? 1),
        };
      const moves = flat ? Math.abs(dx) > Math.abs(dy) : last.glide;
      if (y > box.height) zoom("x");
      else if (x > box.width) zoom("y");
      else if (y < 0 && !pinched) latest.current.trace?.("top", stronger);
      else if (x < 0 && !pinched) latest.current.trace?.("left", stronger);
      else if (pinched) zoom("both");
      else if (like === "zoom" && e.shiftKey) {
        // Some systems turn the wheel sideways while Shift is held.
        latest.current.intensity(Math.exp(-(dy || dx) * 0.0021));
      } else if (moves && !e.altKey) latest.current.pan(-dx, -dy, true);
      else if (like === "zoom" && !e.altKey) zoom("both");
      else latest.current.intensity(stronger);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.code === "Space") space.current = e.type === "keydown";
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKey);
    return () => {
      element.removeEventListener("wheel", onWheel);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKey);
    };
  }, [area]);

  const drag = useRef<{
    from: [number, number];
    last: [number, number];
    pan: boolean;
    moved: boolean;
    shift: boolean;
    alt: boolean;
  } | null>(null);
  const waiting = useRef(0);
  const lastClick = useRef<{ time: number; at: [number, number] } | null>(null);
  useEffect(() => () => window.clearTimeout(waiting.current), []);
  const click = (at: [number, number], e: ReactPointerEvent) => {
    window.clearTimeout(waiting.current);
    const before = lastClick.current;
    const second =
      before !== null &&
      e.timeStamp - before.time < DOUBLE &&
      Math.hypot(at[0] - before.at[0], at[1] - before.at[1]) < 6;
    lastClick.current = second ? null : { time: e.timeStamp, at };
    if (second) return;
    const act = latest.current.click;
    if (latest.current.mayBeDouble()) waiting.current = window.setTimeout(() => act(...at, e), DOUBLE);
    else act(...at, e);
  };
  const place = (e: ReactPointerEvent): [number, number] => {
    const box = area.current && inside(area.current);
    return box ? [e.clientX - box.left, e.clientY - box.top] : [0, 0];
  };

  return {
    onPointerDown: (e: ReactPointerEvent) => {
      if (e.button > 2) return;
      const at = place(e);
      drag.current = {
        from: at,
        last: at,
        pan: e.button !== 0 || space.current,
        moved: false,
        shift: e.shiftKey,
        alt: e.altKey,
      };
      area.current?.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: ReactPointerEvent) => {
      const at = place(e);
      const d = drag.current;
      over.current = at;
      latest.current.move(...at);
      if (!d) return;
      if (!d.moved && Math.hypot(at[0] - d.from[0], at[1] - d.from[1]) < 4) return;
      d.moved = true;
      if (d.pan) latest.current.pan(at[0] - d.last[0], at[1] - d.last[1], false);
      else if (d.alt) latest.current.measure(d.from, at);
      else drawBox(`${d.from.join()} ${at.join()}`);
      d.last = at;
    },
    onPointerUp: (e: ReactPointerEvent) => {
      const d = drag.current;
      drag.current = null;
      drawBox(null);
      if (!d) return;
      const at = place(e);
      if (!d.moved) {
        if (e.button === 0) click(at, e);
      } else if (!d.pan && !d.alt) latest.current.box(d.from, at, d.shift);
    },
    onPointerCancel: () => {
      drag.current = null;
      drawBox(null);
    },
    onPointerLeave: () => {
      over.current = null;
      latest.current.leave();
    },
    onDoubleClick: () => {
      window.clearTimeout(waiting.current);
      latest.current.back();
    },
    onContextMenu: (e: { preventDefault(): void }) => e.preventDefault(),
  };
}
