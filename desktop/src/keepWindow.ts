/** Size and place of the window from one start to the next. */
import type { Rectangle } from "electron";

export interface Kept {
  bounds: Rectangle;
  maximized: boolean;
}

export const USUAL = { width: 1360, height: 880 };
export const SMALLEST = { width: 900, height: 600 };

export function readKept(text: string): Kept | null {
  try {
    const { bounds, maximized } = JSON.parse(text) as Kept;
    const numbers = [bounds.x, bounds.y, bounds.width, bounds.height];
    return numbers.every(Number.isFinite) ? { bounds, maximized: maximized === true } : null;
  } catch {
    return null;
  }
}

/** Where to put it: as before if that is still on a screen, never larger than the screen, else in the middle. */
export function placeOn(area: Rectangle, kept: Kept | null): Rectangle {
  const width = Math.min(kept?.bounds.width ?? USUAL.width, area.width);
  const height = Math.min(kept?.bounds.height ?? USUAL.height, area.height);
  const middle = {
    x: Math.round(area.x + (area.width - width) / 2),
    y: Math.round(area.y + (area.height - height) / 2),
    width,
    height,
  };
  if (!kept) return middle;
  const { x, y } = kept.bounds;
  const reachable =
    x + width > area.x + 80 && x < area.x + area.width - 80 && y >= area.y && y < area.y + area.height - 40;
  if (!reachable) return middle;
  return {
    x: Math.max(area.x, Math.min(x, area.x + area.width - width)),
    y: Math.max(area.y, Math.min(y, area.y + area.height - height)),
    width,
    height,
  };
}
