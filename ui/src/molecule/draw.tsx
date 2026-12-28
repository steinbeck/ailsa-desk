/** From atoms in the plane to lines and letters; shared by structures, fragments and the editor. */
import { subscript } from "../core/formula";

export interface Point {
  x: number;
  y: number;
}

/** What is written at an atom; `h` and `charge` are ready to be shown. */
export interface Mark {
  element: string;
  h?: string;
  charge?: string;
}

interface Label {
  text: string;
  anchor: "start" | "middle" | "end";
  dx: number;
}

interface Line {
  a: number;
  b: number;
  paths: string[];
  /** Lines that stand for something open: any bond, the electrons of an aromatic ring. */
  dotted: string[];
}

export interface Drawing {
  /** left, top, width, height */
  box: readonly [number, number, number, number];
  points: Point[];
  lines: Line[];
  labels: (Label | null)[];
  /** Free side of each atom, as a direction of length one. */
  free: Point[];
}

/** Length of a bond in the drawing. */
export const BOND = 26;
const FONT = 12.5;
const MARGIN = 24;

const CHARGES: Record<number, string> = { [-2]: "²⁻", [-1]: "⁻", 0: "", 1: "⁺", 2: "²⁺" };

export function marked(element: string, h: number, charge: number): Mark {
  return { element, h: h === 0 ? "" : h === 1 ? "H" : `H${subscript(h)}`, charge: CHARGES[charge] ?? "" };
}

function labelOf(mark: Mark, leanLeft: boolean): Label {
  const { element, h = "", charge = "" } = mark;
  if (leanLeft && h) return { text: `${h}${element}${charge}`, anchor: "end", dx: FONT * 0.36 };
  return { text: `${element}${h}${charge}`, anchor: h ? "start" : "middle", dx: h ? -FONT * 0.36 : 0 };
}

export function neighbours(count: number, bonds: readonly { a: number; b: number }[]): number[][] {
  const near: number[][] = Array.from({ length: count }, () => []);
  for (const b of bonds) {
    near[b.a]?.push(b.b);
    near[b.b]?.push(b.a);
  }
  return near;
}

/** `points` are places in the drawing, y pointing down; an atom without a mark is a corner. */
export function draw(
  points: Point[],
  bonds: readonly { a: number; b: number; order: number }[],
  marks: readonly (Mark | null)[],
): Drawing {
  const near = neighbours(points.length, bonds);
  const labels = marks.map((mark, i) => {
    if (!mark) return null;
    const own = points[i] as Point;
    const lean = (near[i] ?? []).reduce((sum, j) => sum + ((points[j]?.x ?? own.x) - own.x), 0);
    return labelOf(mark, lean > BOND * 0.35);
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
    const line = (paths: string[], dotted: string[] = []): Line => ({ a: bond.a, b: bond.b, paths, dotted });
    if (bond.order === 0) return line([], [segment(0, 0)]);
    if (bond.order === 3) return line([segment(0, 0), segment(3.2, 0), segment(-3.2, 0)]);
    if (bond.order === 1) return line([segment(0, 0)]);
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
    const inner = Math.sign(side || 1) * 3.9;
    if (bond.order === 4) return line([segment(0, 0)], [segment(inner, 3.4)]);
    if (terminal || side === 0) return line([segment(1.9, 0), segment(-1.9, 0)]);
    return line([segment(0, 0), segment(inner, 3.4)]);
  });
  // Of sixteen directions the one farthest from every other atom.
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
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  return {
    box: [x0 - MARGIN, y0 - MARGIN, x1 - x0 + 2 * MARGIN, y1 - y0 + 2 * MARGIN],
    points,
    lines,
    labels,
    free,
  };
}

export function viewBox(box: Drawing["box"]): string {
  return box.map(v => v.toFixed(1)).join(" ");
}

/** Bonds of `open`, named `a-b` by their atoms, are drawn as uncertain. */
export function Bonds({ drawing, open }: { drawing: Drawing; open?: ReadonlySet<string> | undefined }) {
  return (
    <g className="bonds">
      {drawing.lines.map(line => (
        <g key={`${line.a}-${line.b}`} data-open={open?.has(`${line.a}-${line.b}`) || undefined}>
          <path d={line.paths.join("")} />
          {line.dotted.length > 0 ? <path className="open-bond" d={line.dotted.join("")} /> : null}
        </g>
      ))}
    </g>
  );
}

/** A broad line below the bonds named, `a-b` by their atoms. */
export function Underlaid({ drawing, bonds }: { drawing: Drawing; bonds: ReadonlySet<string> }) {
  return (
    <g className="bonds-marked">
      {drawing.lines
        .filter(line => bonds.has(`${line.a}-${line.b}`))
        .map(({ a, b }) => {
          const [p, q] = [drawing.points[a] as Point, drawing.points[b] as Point];
          return <path key={`${a}-${b}`} d={`M${p.x} ${p.y}L${q.x} ${q.y}`} />;
        })}
    </g>
  );
}

export function Names({ drawing }: { drawing: Drawing }) {
  return (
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
  );
}

/** Words next to atoms, on their free side. */
export function Beside({
  drawing,
  texts,
  className,
}: {
  drawing: Drawing;
  texts: (string | null)[];
  className: string;
}) {
  return (
    <g className={className}>
      {texts.map((text, i) => {
        const p = drawing.points[i] as Point;
        const side = drawing.free[i] ?? { x: 0, y: 0 };
        return text ? (
          <text
            key={i}
            x={p.x + side.x * 12}
            y={p.y + side.y * 13 + 3.5}
            textAnchor={side.x > 0.3 ? "start" : side.x < -0.3 ? "end" : "middle"}
          >
            {text}
          </text>
        ) : null;
      })}
    </g>
  );
}
