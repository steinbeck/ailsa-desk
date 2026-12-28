/** A structure drawn as an SVG whose atoms are the atoms of the project: they light up with everything else. */
import { useMemo } from "react";
import { subscript } from "../core/formula";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Candidate } from "../generated/Candidate";
import type { CandidateAtom } from "../generated/CandidateAtom";
import { ppm } from "../i18n";

interface Point {
  x: number;
  y: number;
}

interface Drawing {
  box: string;
  points: Point[];
  lines: { a: number; b: number; paths: string[] }[];
  labels: (Label | null)[];
  /** Free side of each atom, as a direction of length one. */
  free: Point[];
}

interface Label {
  text: string;
  anchor: "start" | "middle" | "end";
  dx: number;
}

const BOND = 26;
const FONT = 12.5;

function labelOf(atom: CandidateAtom, degree: number, leanLeft: boolean): Label | null {
  const plainCarbon = atom.element === "C" && atom.charge === 0 && degree > 0;
  if (plainCarbon) return null;
  const h = atom.h === 0 ? "" : atom.h === 1 ? "H" : `H${subscript(atom.h)}`;
  const charge = atom.charge === 0 ? "" : atom.charge === 1 ? "⁺" : atom.charge === -1 ? "⁻" : "²⁺";
  if (leanLeft && h) return { text: `${h}${atom.element}${charge}`, anchor: "end", dx: FONT * 0.36 };
  return { text: `${atom.element}${h}${charge}`, anchor: h ? "start" : "middle", dx: h ? -FONT * 0.36 : 0 };
}

function draw(candidate: Candidate): Drawing {
  const { atoms, bonds } = candidate;
  const lengths = bonds.map(b => {
    const [p, q] = [atoms[b.a], atoms[b.b]];
    return p && q ? Math.hypot(p.x - q.x, p.y - q.y) : 1.5;
  });
  const scale = BOND / ([...lengths].sort((a, b) => a - b)[lengths.length >> 1] ?? 1.5);
  const points = atoms.map(a => ({ x: a.x * scale, y: -a.y * scale }));
  const near: number[][] = atoms.map(() => []);
  for (const b of bonds) {
    near[b.a]?.push(b.b);
    near[b.b]?.push(b.a);
  }
  const labels = atoms.map((atom, i) => {
    const own = points[i] as Point;
    const lean = (near[i] ?? []).reduce((sum, j) => sum + ((points[j]?.x ?? own.x) - own.x), 0);
    return labelOf(atom, near[i]?.length ?? 0, lean > BOND * 0.35);
  });
  const lines = bonds.map(bond => {
    const p = points[bond.a] as Point;
    const q = points[bond.b] as Point;
    const length = Math.hypot(q.x - p.x, q.y - p.y) || 1;
    const ux = (q.x - p.x) / length;
    const uy = (q.y - p.y) / length;
    const from = labels[bond.a] ? 8.5 : 0;
    const to = labels[bond.b] ? 8.5 : 0;
    const segment = (side: number, trim: number) => {
      const s = from + trim;
      const e = length - to - trim;
      return `M${(p.x + ux * s - uy * side).toFixed(1)} ${(p.y + uy * s + ux * side).toFixed(1)}L${(p.x + ux * e - uy * side).toFixed(1)} ${(p.y + uy * e + ux * side).toFixed(1)}`;
    };
    if (bond.order === 3) return { a: bond.a, b: bond.b, paths: [segment(0, 0), segment(3.2, 0), segment(-3.2, 0)] };
    if (bond.order === 2) {
      // The second line lies on the side where the neighbours are: inside a ring.
      let side = 0;
      for (const [centre, other] of [
        [bond.a, bond.b],
        [bond.b, bond.a],
      ] as const) {
        for (const j of near[centre] ?? []) {
          if (j === other) continue;
          const r = points[j] as Point;
          side += Math.sign(-(r.x - p.x) * uy + (r.y - p.y) * ux);
        }
      }
      const terminal = (near[bond.a]?.length ?? 0) === 1 || (near[bond.b]?.length ?? 0) === 1;
      if (terminal || side === 0) return { a: bond.a, b: bond.b, paths: [segment(1.9, 0), segment(-1.9, 0)] };
      const s = Math.sign(side) * 3.9;
      return { a: bond.a, b: bond.b, paths: [segment(0, 0), segment(s, 3.4)] };
    }
    return { a: bond.a, b: bond.b, paths: [segment(0, 0)] };
  });
  // Of eight directions the one farthest from every other atom.
  const free = points.map((p, i) => {
    let best = { x: 0, y: -1 };
    let most = -1;
    for (let k = 0; k < 16; k++) {
      const d = { x: Math.cos((k * Math.PI) / 8), y: Math.sin((k * Math.PI) / 8) };
      const at = { x: p.x + d.x * 21, y: p.y + d.y * 16 };
      const room = Math.min(...points.map((q, j) => (j === i ? 99 : Math.hypot(q.x - at.x, q.y - at.y))));
      if (room > most + 0.5) {
        most = room;
        best = d;
      }
    }
    return best;
  });
  const xs = points.map(p => p.x);
  const ys = points.map(p => p.y);
  const margin = 24;
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  return {
    box: `${(x0 - margin).toFixed(1)} ${(y0 - margin).toFixed(1)} ${(x1 - x0 + 2 * margin).toFixed(1)} ${(y1 - y0 + 2 * margin).toFixed(1)}`,
    points,
    lines,
    labels,
    free,
  };
}

export function Structure({
  candidate,
  label,
  deviations = false,
  maxScale = 1.25,
  lit: litHere,
  ringed,
  onAtom,
  marked,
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
  marked?: ReadonlySet<string> | undefined;
  open?: ReadonlySet<string> | undefined;
}) {
  const drawing = useMemo(() => draw(candidate), [candidate]);
  const lit = useLit();
  const near = useHoverLit();
  const [, , width, height] = drawing.box.split(" ").map(Number);
  return (
    <svg
      className="structure"
      viewBox={drawing.box}
      role="img"
      aria-label={label}
      style={{ maxWidth: (width ?? 0) * maxScale, maxHeight: (height ?? 0) * maxScale }}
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
      {marked && marked.size > 0 ? (
        <g className="bonds-marked">
          {drawing.lines
            .filter(line => marked.has(`${line.a}-${line.b}`))
            .map(({ a, b }) => {
              const [p, q] = [drawing.points[a] as Point, drawing.points[b] as Point];
              return <path key={`${a}-${b}`} d={`M${p.x} ${p.y}L${q.x} ${q.y}`} />;
            })}
        </g>
      ) : null}
      <g className="bonds">
        {drawing.lines.map(line => (
          <path
            key={`${line.a}-${line.b}`}
            d={line.paths.join("")}
            data-open={open?.has(`${line.a}-${line.b}`) || undefined}
          />
        ))}
      </g>
      <g className="atom-names">
        {drawing.labels.map((l, i) => {
          const p = drawing.points[i] as Point;
          return l ? (
            <text key={i} x={p.x + l.dx} y={p.y + FONT * 0.36} textAnchor={l.anchor}>
              {l.text}
            </text>
          ) : null;
        })}
      </g>
      {deviations ? (
        <g className="atom-deviations">
          {candidate.atoms.map((atom, i) => {
            const p = drawing.points[i] as Point;
            return atom.deviation !== null && atom.outside ? (
              <text
                key={i}
                x={p.x + (drawing.free[i]?.x ?? 0) * 12}
                y={p.y + (drawing.free[i]?.y ?? 0) * 13 + 3.5}
                textAnchor={
                  (drawing.free[i]?.x ?? 0) > 0.3 ? "start" : (drawing.free[i]?.x ?? 0) < -0.3 ? "end" : "middle"
                }
              >
                {atom.deviation > 0 ? "+" : "−"}
                {ppm(Math.abs(atom.deviation), 1)}
              </text>
            ) : null;
          })}
        </g>
      ) : null}
    </svg>
  );
}
