/** Rows or columns of a 2D spectrum below each other while its phase is turned: one line far left, one far right, one between. */
import { useLayoutEffect, useRef } from "react";
import { ppm, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { AxisLine, axisName } from "./AxisLine";
import { type Line, setTraces, useBench } from "./bench";
import { useColours } from "./colours";
import type { SpectrumData } from "./data";
import { Pivot } from "./Pivot";
import { type Axis, type Span, whole } from "./scale";
import { drawTrace } from "./trace";
import { useSize } from "./useSize";
import { useViews } from "./views";

export function PhaseLines({ id, data }: { id: string; data: SpectrumData }) {
  const t = useT();
  const dimension = useBench(s => s.dimension);
  const lines = useBench(s => s.lines);
  const mine = lines.filter(l => l.along === dimension).sort((a, b) => b.at - a.at);
  if (mine.length === 0) return <p className="phase-lines empty soft small">{t("process.noLines")}</p>;
  return <Lines id={id} data={data} dimension={dimension} mine={mine} />;
}

function Lines({
  id,
  data,
  dimension,
  mine,
}: {
  id: string;
  data: SpectrumData;
  dimension: number;
  mine: readonly Line[];
}) {
  const t = useT();
  const traces = useBench(s => s.traces);
  const seen = useViews(s => s.seen[id]);
  const axis = data.axes[dimension] as Axis;
  const span = (dimension === 1 ? seen?.x : seen?.y) ?? whole(axis);
  const area = useRef<HTMLDivElement>(null);
  const { width, height } = useSize(area);
  const across = data.axes[1 - dimension];
  const other = axisName(across?.nucleus ?? null, across?.unit ?? "ppm");
  return (
    <div className="phase-lines">
      <div ref={area} className="phase-area">
        {mine.map(line => (
          <div className="phase-line" key={`${line.along} ${line.at}`}>
            <Trace line={line} axis={axis} span={span} />
            <span className="phase-name small">
              {other} {ppm(line.at, dimension === 1 && data.axes[0]?.nucleus !== "1H" ? 1 : 2)}
              {mine.length > 1 ? (
                <Button
                  look="quiet"
                  small
                  aria-label={t("process.dropLine", { at: ppm(line.at, 2) })}
                  onPress={() => setTraces(traces.filter(x => x.along !== line.along || x.at !== line.at))}
                >
                  <Icon name="close" />
                </Button>
              ) : null}
            </span>
          </div>
        ))}
        <svg className="overlay" width={width} height={height} aria-hidden="true">
          <Pivot spectrum={id} dimension={dimension} axis={axis} span={span} length={width} height={height} />
        </svg>
      </div>
      <AxisLine span={span} length={width} side="bottom" name={axisName(axis.nucleus, axis.unit)} />
    </div>
  );
}

function Trace({ line, axis, span }: { line: Line; axis: Axis; span: Span }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, ratio } = useSize(canvas);
  const colours = useColours();
  useLayoutEffect(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || width === 0) return;
    element.width = Math.round(width * ratio);
    element.height = Math.round(height * ratio);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    let most = 1e-30;
    for (const v of line.values) most = Math.max(most, Math.abs(v));
    const zero = height * 0.4;
    context.strokeStyle = colours.rule;
    context.beginPath();
    context.moveTo(0, height - zero);
    context.lineTo(width, height - zero);
    context.stroke();
    context.strokeStyle = colours.sea;
    context.lineWidth = 1.1;
    context.lineJoin = "round";
    drawTrace(
      context,
      line.values,
      { ...axis, first: line.first, step: line.step, size: line.size },
      span,
      { width, height },
      (height * 0.55) / most,
      zero,
    );
  });
  return <canvas ref={canvas} aria-hidden="true" />;
}
