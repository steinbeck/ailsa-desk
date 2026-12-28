import type { SpectrumData } from "./data";

/** Where the contours start if nobody has chosen: low enough for weak correlations, above the noise. */
export function usualLevel(data: SpectrumData): number {
  const most = Math.max(data.high, -data.low) / (data.noise || 1);
  return Math.min(60, Math.max(7, most * 0.018));
}
