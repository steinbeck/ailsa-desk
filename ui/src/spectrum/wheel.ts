/**
 * What a turn of the wheel or a glide of two fingers says. No event tells which device it comes from; Chromium itself notes
 * that it "cannot distinguish trackpad data from data from any other continuous device" (web_input_event_builders_mac.mm).
 * So a 1D spectrum does not ask: up and down is the height, sideways moves. Only a map has to guess, because there up and
 * down can mean the contour level or the place, and either does something sensible.
 */

/** The parts of a `WheelEvent` that matter. `wheelDeltaY` is old, but the only trace of the notches of a wheel. */
export interface Turn {
  deltaX: number;
  deltaY: number;
  deltaMode: number;
  wheelDeltaY?: number;
}

/** One notch of a wheel in `wheelDeltaY`. */
const NOTCH = 120;
/** `wheelDeltaY` for each pixel of a glide: 3 on the Mac (120 for 40 pixels), 1 on Windows and Linux. */
const GLIDE = [3, 1];

/**
 * How far it was turned, in pixels, down is positive. The Mac makes the first notch of a wheel 4 pixels and only faster turns
 * more, so that a slow notch would do next to nothing. A notch therefore counts for at least the 40 pixels it stands for.
 */
export function turned(e: Turn): number {
  const pixels = e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1);
  return Math.sign(pixels) * Math.max(Math.abs(pixels), Math.abs(e.wheelDeltaY ?? 0) / 3);
}

/**
 * True for two fingers on a trackpad, as far as one can tell. `zoom` is the text size of the window: Chromium divides the
 * notches by it, so that at 120 % a whole notch reads 99.
 */
export function glides(e: Turn, zoom: number): boolean {
  if (e.deltaMode !== 0) return false;
  if (e.deltaX !== 0) return true;
  const units = Math.abs(e.wheelDeltaY ?? 0);
  const notches = Math.round((units * zoom) / NOTCH);
  // Whole numbers are cut off after the division, hence the room for one unit.
  if (notches > 0 && Math.abs(units - (notches * NOTCH) / zoom) <= 1.01) return false;
  // Parts of a notch: a fine wheel has a relation of its own between notches and pixels, a trackpad a fixed one.
  return GLIDE.some(per => Math.abs(units - per * Math.abs(e.deltaY)) <= 1.01);
}
