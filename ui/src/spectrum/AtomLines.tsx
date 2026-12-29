/**
 * Shifts of the chosen atoms as lines across a spectrum: where their signals and correlations have to lie. In 1D spectra as
 * well, also where nobody has picked a signal: the protons of an atom in the 1H spectrum, its carbon in a DEPT.
 */
import { useAll } from "../core/project";
import { useHoverLit, useLit } from "../core/selection";
import { type Axis, type Span, toPixel } from "./scale";

interface Direction {
  axis: Axis;
  span: Span;
  length: number;
}

export function AtomLines({ x, y, height }: { x: Direction; y: Direction | null; height: number }) {
  const atoms = useAll("atom");
  const lit = useLit();
  const near = useHoverLit();
  const lines = atoms.flatMap(atom => {
    if (!lit.has(atom.id) && !near.has(atom.id)) return [];
    const on = ({ axis, span, length }: Direction) => {
      const own = axis.nucleus === "1H" ? atom.proton_shifts : [];
      const carbon = axis.nucleus === "13C" && atom.element === "C" && atom.shift !== null ? [atom.shift] : own;
      return carbon.map(v => toPixel(span, length, v)).filter(at => at >= 0 && at <= length);
    };
    const drawn = [
      ...on(x).map(at => `M${at.toFixed(1)} 0V${height}`),
      ...(y ? on(y).map(at => `M0 ${at.toFixed(1)}H${x.length}`) : []),
    ];
    // Both protons of a CH2 may lie at the same place.
    return [...new Set(drawn)].map(d => ({ key: `${atom.id} ${d}`, d, lit: lit.has(atom.id) }));
  });
  return (
    <g className="atom-lines">
      {lines.map(l => (
        <path key={l.key} d={l.d} data-lit={l.lit || undefined} />
      ))}
    </g>
  );
}
