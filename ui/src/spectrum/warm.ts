/**
 * Runs beside the window (worker). The graphics card translates the programs of the maps when they are first used. Until the
 * system has kept the result, that is once after an installation, this takes 0.2 s, and the window stood still for it at the
 * click on the first map.
 */
import { drawOnce } from "./contours";

try {
  drawOnce(new OffscreenCanvas(16, 16));
} catch {
  // Without a graphics card there is nothing to prepare; the map says so itself when it is needed.
}
self.close();
