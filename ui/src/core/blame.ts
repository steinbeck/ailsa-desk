/** What is said about the atoms that were not tried when nothing fits. */
import type { Blame } from "../generated/Blame";
import type { Key } from "../i18n";

/** What was tried, unless the list says it all. That time ran out is said whatever was found until then. */
export function untried(blame: Pick<Blame, "fits" | "atoms" | "all_atoms">): Key | null {
  if (blame.fits) return null;
  if (blame.atoms.length > 0) return blame.all_atoms ? null : "doubts.blameMoreAtoms";
  return blame.all_atoms ? "doubts.blameNoAtoms" : "doubts.blameSomeAtoms";
}
