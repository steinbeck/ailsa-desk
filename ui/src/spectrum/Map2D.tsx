/** The contours of one 2D spectrum in a part of the plane; several can lie on top of each other. */
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { request } from "../core/client";
import { moment } from "../core/measure";
import { useT } from "../i18n";
import { useColours } from "./colours";
import { Computed } from "./computed";
import { Contours, type Painter } from "./contours";
import type { Layer } from "./layers";
import { usualLevel } from "./level";
import { type Axis, indexAt, type Span } from "./scale";
import { useViews } from "./views";

const FACTOR = 1.35;

export function Map2D({
  layer: { spectrum, data },
  x,
  y,
  width,
  height,
  ratio,
  areas = false,
}: {
  layer: Layer;
  x: Span;
  y: Span;
  width: number;
  height: number;
  ratio: number;
  areas?: boolean;
}) {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  const colours = useColours();
  const level = useViews(s => s.level[spectrum.id]) ?? usualLevel(data);
  const [painter, setPainter] = useState<Painter | null>(null);
  /** Why the graphics card is not used; null while it is. */
  const [refused, setRefused] = useState<string | null>(null);
  const [yAxis, xAxis] = data.axes as unknown as [Axis, Axis];

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    if (refused !== null) {
      request("diagnostics.note", { text: `2D spectrum without graphics card: ${refused}` }).catch(() => {});
      setPainter(new Computed(element));
      return;
    }
    try {
      setPainter(new Contours(element));
    } catch (error) {
      setRefused(String(error));
    }
    // A driver that starts anew, or a computer that slept, can take the card away at any time.
    const lost = () => setRefused("the graphics card was taken away");
    element.addEventListener("webglcontextlost", lost);
    return () => element.removeEventListener("webglcontextlost", lost);
  }, [refused]);
  // Before the drawing below, in the same step: a frame that came in between would draw nothing, and nobody would repeat it.
  useLayoutEffect(() => {
    if (!painter || !data.matrix) return;
    try {
      painter.load(data.matrix);
    } catch (error) {
      setRefused(String(error));
    }
  }, [painter, data]);

  useLayoutEffect(() => {
    if (!painter || width === 0 || !data.matrix) return;
    const frame = requestAnimationFrame(() => {
      painter.draw(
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
          positive: areas ? colours.mark3 : colours.positive,
          negative: areas ? colours.sand3 : colours.negative,
          areas,
        },
        width,
        height,
        ratio,
      );
      moment(`drawn ${spectrum.id}`);
    });
    return () => cancelAnimationFrame(frame);
  });

  return (
    <>
      {/* A canvas that has met the graphics card can no longer be painted by hand, so there is another one for that. */}
      <canvas
        key={refused === null ? "card" : "computed"}
        ref={canvas}
        aria-hidden="true"
        data-areas={areas || undefined}
        data-computed={refused !== null || undefined}
      />
      {refused !== null && !areas ? <p className="map-note small">{t("spectra.computed")}</p> : null}
    </>
  );
}
