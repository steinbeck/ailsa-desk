/** Phases as the core understands them: `phase0 + phase1 * (position - pivot)`, positions as fractions of the axis. */
import type { DimRecipe } from "../generated/DimRecipe";

/** Another pivot for the same phases: the spectrum stays as it is. */
export function pivoted(d: DimRecipe, pivot: number): DimRecipe {
  return { ...d, pivot, phase0: turned(d.phase0 + d.phase1 * (pivot - d.pivot)) };
}

/** The same angle between -180 and 180 degrees. */
export function turned(angle: number): number {
  const rest = (((angle + 180) % 360) + 360) % 360;
  return rest === 0 ? 180 : rest - 180;
}
