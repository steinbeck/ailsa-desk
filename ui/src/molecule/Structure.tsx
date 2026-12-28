/** A structure drawn as an SVG whose atoms are the atoms of the project: they light up with everything else. */
import { useMemo } from "react";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Candidate } from "../generated/Candidate";
import { ppm } from "../i18n";
import {
  Beside,
  BOND,
  Bonds,
  type Drawing,
  draw,
  marked,
  Names,
  neighbours,
  type Point,
  Underlaid,
  viewBox,
} from "./draw";

function drawn({ atoms, bonds }: Candidate): Drawing {
  const lengths = bonds.map(b => {
    const [p, q] = [atoms[b.a], atoms[b.b]];
    return p && q ? Math.hypot(p.x - q.x, p.y - q.y) : 1.5;
  });
  const scale = BOND / ([...lengths].sort((a, b) => a - b)[lengths.length >> 1] ?? 1.5);
  const near = neighbours(atoms.length, bonds);
  const marks = atoms.map((atom, i) => {
    const corner = atom.element === "C" && atom.charge === 0 && (near[i]?.length ?? 0) > 0;
    return corner ? null : marked(atom.element, atom.h, atom.charge);
  });
  return draw(
    atoms.map(a => ({ x: a.x * scale, y: -a.y * scale })),
    bonds,
    marks,
  );
}

export function Structure({
  candidate,
  label,
  deviations = false,
  maxScale = 1.25,
  lit: litHere,
  ringed,
  onAtom,
  underlaid,
  open,
}: {
  candidate: Candidate;
  label: string;
  /** Write the deviation next to atoms that do not fit. */
  deviations?: boolean;
  maxScale?: number;
  /** For structures that are not part of the project: atoms to mark and to ring, and the one under the pointer, by position. */
  lit?: ReadonlySet<number> | undefined;
  ringed?: ReadonlySet<number>;
  onAtom?: (position: number | null) => void;
  /** Bonds to underlay, and bonds drawn as uncertain, as `a-b` with the positions of the candidate. */
  underlaid?: ReadonlySet<string> | undefined;
  open?: ReadonlySet<string> | undefined;
}) {
  const drawing = useMemo(() => drawn(candidate), [candidate]);
  const lit = useLit();
  const near = useHoverLit();
  const [, , width, height] = drawing.box;
  return (
    <svg
      className="structure"
      viewBox={viewBox(drawing.box)}
      role="img"
      aria-label={label}
      style={{ maxWidth: width * maxScale, maxHeight: height * maxScale }}
    >
      {candidate.atoms.map((atom, i) => {
        const p = drawing.points[i] as Point;
        const isLit = (atom.id !== null && lit.has(atom.id)) || litHere?.has(i) === true;
        const isNear = atom.id !== null && near.has(atom.id);
        return (
          // biome-ignore lint/a11y/noStaticElementInteractions: the same atoms can be reached in the list
          <g
            key={i}
            onClick={() => atom.id && pick(atom.id)}
            onPointerEnter={() => (onAtom ? onAtom(i) : hover(atom.id))}
            onPointerLeave={() => (onAtom ? onAtom(null) : hover(null))}
          >
            {atom.outside || ringed?.has(i) ? <circle cx={p.x} cy={p.y} r="9.5" className="atom-outside" /> : null}
            <circle
              cx={p.x}
              cy={p.y}
              r="9"
              className="atom-area"
              data-lit={isLit || undefined}
              data-near={isNear || undefined}
            />
          </g>
        );
      })}
      {underlaid && underlaid.size > 0 ? <Underlaid drawing={drawing} bonds={underlaid} /> : null}
      <Bonds drawing={drawing} open={open} />
      <Names drawing={drawing} />
      {deviations ? (
        <Beside
          drawing={drawing}
          className="atom-deviations"
          texts={candidate.atoms.map(({ deviation, outside }) =>
            deviation !== null && outside ? `${deviation > 0 ? "+" : "−"}${ppm(Math.abs(deviation), 1)}` : null,
          )}
        />
      ) : null}
    </svg>
  );
}
