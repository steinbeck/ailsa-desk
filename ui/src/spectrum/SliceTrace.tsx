/**
 * A row or column of a 2D spectrum beside the matching 1D spectrum, so that the shape of the lines tells which of two
 * overlapping signals answers. It follows the pointer until it is kept with a click.
 */
import { useEffect, useRef } from "react";
import { ppm, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { axisName } from "./AxisLine";
import { useColours } from "./colours";
import type { SpectrumData } from "./data";
import { type Axis, indexAt, type Span, valueAt } from "./scale";
import { drawTrace, largest } from "./trace";
import { keepSlice, watchPlace } from "./views";

/** The numbers of a row (`x`) or a column (`y`) at a position of the other axis, and where exactly it was taken. */
export function sliceOf(data: SpectrumData, along: "x" | "y", at: number): { values: Float32Array; at: number } | null {
  const [vertical, horizontal] = data.axes as unknown as [Axis, Axis];
  const across = along === "x" ? vertical : horizontal;
  const i = Math.round(indexAt(across, at));
  if (i < 0 || i >= across.size) return null;
  const n = horizontal.size;
  const values =
    along === "x"
      ? data.values.subarray(i * n, (i + 1) * n)
      : Float32Array.from({ length: vertical.size }, (_, r) => data.values[r * n + i] ?? 0);
  return { values, at: valueAt(across, i) };
}

export function SliceTrace({
  id,
  data,
  edge,
  span,
  length,
  kept,
}: {
  id: string;
  data: SpectrumData;
  edge: "top" | "left";
  span: Span;
  length: number;
  kept: readonly [number, number] | null;
}) {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  const name = useRef<HTMLSpanElement>(null);
  const colours = useColours();
  const depth = edge === "top" ? 56 : 48;
  const top = edge === "top";
  const axis = data.axes[top ? 1 : 0] as Axis;
  const across = data.axes[top ? 0 : 1];
  useEffect(() => {
    const draw = (place: readonly [number, number] | null) => {
      const element = canvas.current;
      const context = element?.getContext("2d");
      if (!element || !context || length === 0) return;
      const ratio = window.devicePixelRatio;
      const [w, h] = top ? [length, depth] : [depth, length];
      element.width = Math.round(w * ratio);
      element.height = Math.round(h * ratio);
      const slice = place && sliceOf(data, top ? "x" : "y", place[top ? 0 : 1]);
      if (name.current) {
        name.current.textContent = slice
          ? `${axisName(across?.nucleus ?? null, across?.unit ?? "ppm")} ${ppm(slice.at, across?.nucleus === "1H" ? 2 : 1)}`
          : "";
      }
      if (!slice) return;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.strokeStyle = colours.mark;
      context.lineWidth = 1;
      context.lineJoin = "round";
      const most = largest(slice.values, axis, span);
      const area = { width: w, height: h, vertical: !top };
      drawTrace(context, slice.values, axis, span, area, most > 0 ? (depth - 12) / most : 0, 5);
    };
    if (kept) {
      draw(kept);
      return;
    }
    return watchPlace(id, draw);
  }, [id, data, axis, across, span, length, kept, colours, depth, top]);
  return (
    <div className={`slice slice-${edge}`}>
      <canvas ref={canvas} style={top ? { width: length, height: depth } : { width: depth, height: length }} />
      <span className="slice-name small">
        <span ref={name} />
        {kept && top ? (
          <Button look="quiet" small aria-label={t("slice.release")} onPress={() => keepSlice(id, null)}>
            <Icon name="close" />
          </Button>
        ) : null}
      </span>
    </div>
  );
}
