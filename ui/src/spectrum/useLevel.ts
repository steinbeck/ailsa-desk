import type { Spectrum } from "../generated/Spectrum";
import { useSpectrumData } from "./data";
import { usualLevel } from "./level";
import { setLevel, useViews } from "./views";

/** Lowest contour of a 2D spectrum as a multiple of the noise, or the magnification of a 1D spectrum. */
export function useLevel(spectrum: Spectrum): [number, (level: number) => void] {
  const { data } = useSpectrumData(spectrum);
  const level = useViews(s => s.level[spectrum.id]);
  return [level ?? (data?.matrix ? usualLevel(data) : 1), next => setLevel(spectrum.id, next)];
}
