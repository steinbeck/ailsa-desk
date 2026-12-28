/** A fragment as a picture: what is open looks open. */
import { useMemo } from "react";
import { subscript } from "../core/formula";
import { useProject } from "../core/project";
import { Beside, BOND, Bonds, type Drawing, draw, type Mark, marked, Names, neighbours, viewBox } from "./draw";
import { type Drawn, type DrawnAtom, filled, LENGTH } from "./edits";

/** Stands for every element. */
export const MARK_ANY = "*";

/** `CH₁,₂` where only certain numbers are possible, nothing where the bonds alone say how many there can be. */
function markOf(atom: DrawnAtom, degree: number): Mark | null {
  const { element, hydrogens } = atom;
  const most = element === "C" ? 4 - degree : 3;
  const open = Array.from({ length: Math.max(0, most) + 1 }, (_, h) => h).every(h => hydrogens.includes(h));
  if (hydrogens.length === 0 || open) return element === "C" && degree > 0 ? null : { element };
  if (hydrogens.length === 1 && hydrogens[0] === 1) return { element, h: "H" };
  return { element, h: `H${hydrogens.map(subscript).join(",")}` };
}

export function drawn(d: Drawn, kind: "fragment" | "structure" = "fragment"): Drawing {
  const near = neighbours(d.atoms.length, d.bonds);
  const scale = BOND / LENGTH;
  return draw(
    d.atoms.map(a => ({ x: a.x * scale, y: -a.y * scale })),
    d.bonds,
    d.atoms.map((atom, i) => {
      const degree = near[i]?.length ?? 0;
      if (kind === "fragment") return markOf(atom, degree);
      const corner = atom.element === "C" && !atom.charge && degree > 0;
      return corner ? null : marked(atom.element, filled(d, i), atom.charge ?? 0);
    }),
  );
}

export function FragmentPicture({ value, label, maxScale = 0.9 }: { value: Drawn; label: string; maxScale?: number }) {
  const drawing = useMemo(() => drawn(value), [value]);
  const entities = useProject(s => s.entities);
  const [, , width, height] = drawing.box;
  return (
    <svg
      className="structure"
      viewBox={viewBox(drawing.box)}
      role="img"
      aria-label={label}
      style={{ maxWidth: width * maxScale, maxHeight: height * maxScale }}
    >
      <Bonds drawing={drawing} />
      <Names drawing={drawing} />
      <Beside
        drawing={drawing}
        className="atom-signals"
        texts={value.atoms.map(a => {
          const known = a.is ? entities.get(a.is) : undefined;
          return known?.type === "atom" ? known.label : null;
        })}
      />
    </svg>
  );
}
