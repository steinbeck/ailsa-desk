/** Wheel, trackpad, drag and keys on a spectrum, as `docs/dev/interaction.md` says. */
import { type PointerEvent as ReactPointerEvent, type RefObject, useEffect, useRef } from "react";
import { usePreferences } from "../core/preferences";

export interface Handlers {
  /** Zoom around a point given in pixels; `axis` limits it to one axis. */
  zoom(x: number, y: number, factor: number, axis: "both" | "x" | "y"): void;
  /** Move the visible part by pixels. */
  pan(dx: number, dy: number, done: boolean): void;
  /** Intensity or contour level; more than 1 shows weaker signals. */
  intensity(factor: number): void;
  /** Rectangle drawn with the left button, in pixels. */
  box(from: [number, number], to: [number, number], zoom: boolean): void;
  click(x: number, y: number, event: ReactPointerEvent): void;
  move(x: number, y: number): void;
  leave(): void;
  back(): void;
}

/** A wheel turns in whole notches, a trackpad glides in both directions. */
function isTrackpad(e: WheelEvent): boolean {
  const notch = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY ?? 0;
  if (e.deltaMode !== 0) return false;
  return e.deltaX !== 0 || (notch !== 0 && Math.abs(notch) % 120 !== 0);
}

export function usePointer(
  area: RefObject<HTMLElement | null>,
  handlers: Handlers,
  drawBox: (box: string | null) => void,
) {
  const latest = useRef(handlers);
  latest.current = handlers;
  const space = useRef(false);

  useEffect(() => {
    const element = area.current;
    if (!element) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const box = element.getBoundingClientRect();
      const [x, y] = [e.clientX - box.left, e.clientY - box.top];
      const unit = e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1;
      const [dx, dy] = [e.deltaX * unit, e.deltaY * unit];
      const outside = y > box.height ? "x" : x < 0 || x > box.width ? "y" : "both";
      const zoom = () => latest.current.zoom(x, y, Math.exp(dy * (Math.abs(dy) < 30 ? 0.012 : 0.0022)), outside);
      const zooming = usePreferences.getState().wheel === "zoom";
      if (e.ctrlKey || e.metaKey) zoom();
      // With Shift some systems report a turn of the wheel as sideways.
      else if (zooming && e.shiftKey) latest.current.intensity(Math.exp(-(dy || dx) * 0.0021));
      else if (isTrackpad(e) && !e.altKey) latest.current.pan(-dx, -dy, true);
      else if (zooming && !e.altKey) zoom();
      else latest.current.intensity(Math.exp(-dy * 0.0021));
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
  } | null>(null);
  const place = (e: ReactPointerEvent): [number, number] => {
    const box = area.current?.getBoundingClientRect();
    return box ? [e.clientX - box.left, e.clientY - box.top] : [0, 0];
  };

  return {
    onPointerDown: (e: ReactPointerEvent) => {
      if (e.button > 2) return;
      const at = place(e);
      drag.current = { from: at, last: at, pan: e.button !== 0 || space.current, moved: false, shift: e.shiftKey };
      area.current?.setPointerCapture(e.pointerId);
    },
    onPointerMove: (e: ReactPointerEvent) => {
      const at = place(e);
      const d = drag.current;
      latest.current.move(...at);
      if (!d) return;
      if (!d.moved && Math.hypot(at[0] - d.from[0], at[1] - d.from[1]) < 4) return;
      d.moved = true;
      if (d.pan) latest.current.pan(at[0] - d.last[0], at[1] - d.last[1], false);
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
        if (e.button === 0) latest.current.click(...at, e);
      } else if (!d.pan) latest.current.box(d.from, at, d.shift);
    },
    onPointerCancel: () => {
      drag.current = null;
      drawBox(null);
    },
    onPointerLeave: () => latest.current.leave(),
    onDoubleClick: () => latest.current.back(),
    onContextMenu: (e: { preventDefault(): void }) => e.preventDefault(),
  };
}
