/** A number that can be typed, stepped with the arrow keys and turned by dragging its name. */
import { type KeyboardEvent, type PointerEvent, useId, useRef, useState } from "react";

export function Dial({
  label,
  value,
  onChange,
  onEnd,
  digits = 1,
  step = 1,
  perPixel = step,
  min = -Infinity,
  max = Infinity,
  unit,
  hint,
}: {
  label: string;
  value: number;
  onChange: (value: number) => void;
  /** Called once a drag is over. */
  onEnd?: () => void;
  digits?: number;
  /** One press of an arrow key; ten times as much with Shift, a tenth with Alt. */
  step?: number;
  /** Change for each pixel dragged; a tenth of it with Ctrl or Cmd. */
  perPixel?: number;
  min?: number;
  max?: number;
  unit?: string;
  hint?: string;
}) {
  const id = useId();
  const [text, setText] = useState<string | null>(null);
  const drag = useRef<{ x: number; value: number } | null>(null);
  const [turning, setTurning] = useState(false);
  const give = (next: number) => {
    if (Number.isFinite(next)) onChange(Math.min(max, Math.max(min, Number(next.toFixed(6)))));
  };
  const commit = () => {
    if (text !== null && text.trim() !== "") give(Number(text.replace(",", ".").replace("−", "-")));
    setText(null);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Enter") commit();
    else if (e.key === "Escape" && text !== null) {
      setText(null);
      e.stopPropagation();
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const by = step * (e.shiftKey ? 10 : e.altKey ? 0.1 : 1);
      setText(null);
      give(value + (e.key === "ArrowUp" ? by : -by));
    }
  };
  return (
    <div className="dial" data-turning={turning || undefined}>
      <label
        htmlFor={id}
        className="dial-name"
        title={hint}
        onPointerDown={(e: PointerEvent<HTMLElement>) => {
          if (e.button !== 0) return;
          drag.current = { x: e.clientX, value };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={e => {
          const d = drag.current;
          if (!d) return;
          const by = e.clientX - d.x;
          if (by === 0) return;
          setTurning(true);
          d.x = e.clientX;
          d.value = Math.min(max, Math.max(min, d.value + by * perPixel * (e.ctrlKey || e.metaKey ? 0.1 : 1)));
          give(d.value);
        }}
        onPointerUp={() => {
          if (drag.current && turning) onEnd?.();
          drag.current = null;
          setTurning(false);
        }}
        onPointerCancel={() => {
          drag.current = null;
          setTurning(false);
        }}
      >
        <span aria-hidden="true" className="dial-grip" />
        {label}
      </label>
      <input
        id={id}
        className="field"
        inputMode="decimal"
        value={text ?? value.toFixed(digits)}
        onChange={e => setText(e.target.value)}
        onFocus={e => e.target.select()}
        onBlur={commit}
        onKeyDown={onKeyDown}
      />
      <span className="small soft">{unit}</span>
    </div>
  );
}
