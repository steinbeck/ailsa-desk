/** The threshold above which signals are looked for, as a line that can be dragged, and what it would find. */
import { useEffect, useRef } from "react";
import { useT } from "../i18n";
import type { SpectrumData } from "./data";
import { forgetFound, lookForSignals, setThreshold, USUAL_THRESHOLD, useMarking } from "./marking";
import type { Place } from "./place";
import { toPixel } from "./scale";

export function Threshold({ id, data, place }: { id: string; data: SpectrumData; place: Place }) {
  const t = useT();
  const level = useMarking(s => s.threshold[id]) ?? USUAL_THRESHOLD;
  const found = useMarking(s => (s.found?.spectrum === id ? s.found : null));
  const line = useRef<SVGGElement>(null);
  useEffect(() => {
    lookForSignals(id);
    return forgetFound;
  }, [id]);
  if (!(data.noise > 0)) return null;
  const { x, width, height, base, scale } = place;
  const y = (times: number) => base - (data.offset + times * data.noise) * scale;
  const at = y(level);
  const down = data.low < -4 * data.noise ? y(-level) : null;
  const shown = Math.min(height - 1, Math.max(1, at));
  return (
    <g className="threshold">
      {found?.peaks.map(p => {
        const px = toPixel(x, width, p.at[0] ?? 0);
        if (px < 0 || px > width) return null;
        const tip = Math.max(6, Math.min(height - 4, base - p.height * scale + (p.height < 0 ? 5 : -5)));
        return <circle key={p.at[0]} cx={px} cy={tip} r={3} data-role={p.role} />;
      })}
      {down === null ? null : <path className="threshold-line" d={`M0 ${down.toFixed(1)}H${width}`} />}
      <g
        ref={line}
        className="threshold-handle"
        onPointerDown={e => {
          if (e.button !== 0) return;
          e.stopPropagation();
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={e => {
          const box = line.current?.ownerSVGElement?.getBoundingClientRect();
          if (!box || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
          e.stopPropagation();
          setThreshold(id, ((base - (e.clientY - box.top)) / scale - data.offset) / data.noise);
        }}
      >
        <title>{t("signals.thresholdHint")}</title>
        <path className="threshold-reach" d={`M0 ${shown}H${width}`} />
        <path className="threshold-line" d={`M0 ${shown}H${width}`} />
        <text x={6} y={shown > 24 ? shown - 6 : shown + 15}>
          {t("peak.snr", { n: Math.round(level) })}
          {found ? `, ${t("signals.count", { n: found.peaks.length })}` : ""}
        </text>
      </g>
    </g>
  );
}
