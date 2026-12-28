/** The edge of a side column: drag it, move it with the arrow keys, double-click for the usual width. */
import type { KeyboardEvent, PointerEvent } from "react";
import { useT } from "../i18n";
import { dragSide, keepWidth, RANGE, type Side, toggleSide, USUAL, useColumns } from "./layout";

export function Splitter({ side }: { side: Side }) {
  const t = useT();
  const { open, width } = useColumns();
  if (!open[side]) return null;
  const now = width[side];
  // To the right means wider on the left side and narrower on the right one.
  const sign = side === "left" ? 1 : -1;
  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const edge = e.currentTarget;
    const start = e.clientX;
    edge.setPointerCapture(e.pointerId);
    const move = (m: globalThis.PointerEvent) => dragSide(side, now + sign * (m.clientX - start));
    const end = () => {
      edge.removeEventListener("pointermove", move);
      void keepWidth(side);
    };
    edge.addEventListener("pointermove", move);
    edge.addEventListener("lostpointercapture", end, { once: true });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const step = e.shiftKey ? 64 : 16;
    const to: Record<string, number> = {
      ArrowLeft: now - sign * step,
      ArrowRight: now + sign * step,
      Home: RANGE[side][0],
      End: RANGE[side][1],
    };
    const wanted = to[e.key];
    if (wanted !== undefined) void keepWidth(side, wanted);
    else if (e.key === "Enter") toggleSide(side, false);
    else return;
    e.preventDefault();
  };
  return (
    <div
      role="separator"
      tabIndex={0}
      className="splitter"
      data-side={side}
      aria-orientation="vertical"
      aria-label={t(side === "left" ? "columns.leftWidth" : "columns.rightWidth")}
      aria-valuenow={Math.round(now)}
      aria-valuemin={RANGE[side][0]}
      aria-valuemax={RANGE[side][1]}
      aria-controls={`side-${side}`}
      onPointerDown={onPointerDown}
      onKeyDown={onKeyDown}
      onDoubleClick={() => void keepWidth(side, USUAL[side])}
    />
  );
}
