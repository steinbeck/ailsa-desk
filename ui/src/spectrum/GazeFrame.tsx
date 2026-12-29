/** The part of a spectrum the AI is looking at, as a frame with its name on it. */
import { useGaze } from "../core/gaze";
import { useT } from "../i18n";
import { type Span, toPixel } from "./scale";

export function GazeFrame({
  id,
  x,
  y,
  width,
  height,
}: {
  id: string;
  x: Span;
  /** None for a 1D spectrum: there a stretch has no upper and lower end. */
  y: Span | null;
  width: number;
  height: number;
}) {
  const t = useT();
  const gaze = useGaze(s => s.gaze);
  if (gaze?.spectrum !== id || !gaze.region || width === 0) return null;
  const across = gaze.region.at(-1) as Span;
  const [left, right] = across.map(v => toPixel(x, width, v)) as [number, number];
  const [top, bottom] =
    y && gaze.region[0] ? (gaze.region[0].map(v => toPixel(y, height, v)) as [number, number]) : [1, height - 1];
  if (right < 0 || left > width || bottom < 0 || top > height) return null;
  // The name stays in sight as long as any of the frame does.
  const at = [Math.min(Math.max(left, 0), width - 24), Math.min(Math.max(top, 0), height - 16)] as const;
  return (
    <g className="gaze">
      <rect className="gaze-frame" x={left} y={top} width={right - left} height={bottom - top} />
      <rect className="gaze-plate" x={at[0]} y={at[1]} width={22} height={15} />
      <text x={at[0] + 11} y={at[1] + 11.5} textAnchor="middle">
        {t("record.ai")}
      </text>
    </g>
  );
}
