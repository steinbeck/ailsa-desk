/** Side columns: how wide, open or folded away. Kept in the settings; narrow windows show one side at a time. */
import { create } from "zustand";
import { setPreferences, usePreferences } from "../core/preferences";

export type Side = "left" | "right";

/** Below this width the stage would be too small between two columns. */
const NARROW = 1000;
const STAGE = 400;
export const RANGE: Record<Side, [number, number]> = { left: [200, 460], right: [230, 560] };
export const USUAL: Record<Side, number> = { left: 240, right: 272 };

const useWindow = create(() => ({ width: window.innerWidth }));
window.addEventListener("resize", () => useWindow.setState({ width: window.innerWidth }));

/** In a narrow window: the side that is open. The wide layout stays as it was. */
const useNarrow = create<{ side: Side | null }>(() => ({ side: "left" }));
/** While dragging; written to the settings at the end. */
const useDrag = create<Partial<Record<Side, number>>>(() => ({}));

export interface Columns {
  narrow: boolean;
  open: Record<Side, boolean>;
  width: Record<Side, number>;
}

function clamp(side: Side, width: number): number {
  return Math.round(Math.min(RANGE[side][1], Math.max(RANGE[side][0], width)));
}

function columns(window: number, side: Side | null, drag: Partial<Record<Side, number>>): Columns {
  const { layout } = usePreferences.getState();
  const narrow = window < NARROW;
  const open = narrow
    ? { left: side === "left", right: side === "right" }
    : { left: layout.left_open, right: layout.right_open };
  const width = { left: clamp("left", drag.left ?? layout.left), right: clamp("right", drag.right ?? layout.right) };
  // The stage keeps its room: columns set up on a larger screen give way.
  const over = (open.left ? width.left : 0) + (open.right ? width.right : 0) + STAGE - window;
  if (over > 0) {
    const last: Side = open.right ? "right" : "left";
    const give = Math.min(over, width[last] - RANGE[last][0]);
    width[last] -= give;
    if (open.left && last === "right") width.left -= Math.min(over - give, width.left - RANGE.left[0]);
  }
  return { narrow, open, width };
}

export function useColumns(): Columns {
  const window = useWindow(s => s.width);
  const side = useNarrow(s => s.side);
  const drag = useDrag();
  usePreferences(s => s.layout);
  return columns(window, side, drag);
}

export function columnsNow(): Columns {
  return columns(useWindow.getState().width, useNarrow.getState().side, useDrag.getState());
}

export function toggleSide(side: Side, open?: boolean): void {
  const now = columnsNow();
  const next = open ?? !now.open[side];
  if (now.narrow) {
    if (next) useNarrow.setState({ side });
    else if (now.open[side]) useNarrow.setState({ side: null });
    return;
  }
  void setPreferences({ layout: side === "left" ? { left_open: next } : { right_open: next } });
}

export function dragSide(side: Side, width: number): void {
  useDrag.setState({ [side]: clamp(side, width) });
}

export async function keepWidth(side: Side, width?: number): Promise<void> {
  const value = clamp(side, width ?? useDrag.getState()[side] ?? USUAL[side]);
  await setPreferences({ layout: side === "left" ? { left: value } : { right: value } });
  useDrag.setState({ [side]: undefined } as Partial<Record<Side, number>>);
}
