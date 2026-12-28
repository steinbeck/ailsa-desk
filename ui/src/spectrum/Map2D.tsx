/** The contours of one 2D spectrum in a part of the plane; several can lie on top of each other. */
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { moment } from "../core/measure";
import { useColours } from "./colours";
import { Contours } from "./contours";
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
  const canvas = useRef<HTMLCanvasElement>(null);
  const colours = useColours();
  const level = useViews(s => s.level[spectrum.id]) ?? usualLevel(data);
  const [contours, setContours] = useState<Contours | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [yAxis, xAxis] = data.axes as unknown as [Axis, Axis];

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    try {
      setContours(new Contours(element));
    } catch (error) {
      setFailure(String(error));
    }
  }, []);
  useEffect(() => {
    if (contours && data.matrix) {
      try {
        contours.load(data.matrix);
      } catch (error) {
        setFailure(String(error));
      }
    }
  }, [contours, data]);

  useLayoutEffect(() => {
    if (!contours || width === 0 || !data.matrix) return;
    const frame = requestAnimationFrame(() => {
      contours.draw(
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

  return failure ? (
    <p className="empty attention">{failure}</p>
  ) : (
    <canvas ref={canvas} aria-hidden="true" data-areas={areas || undefined} />
  );
}
