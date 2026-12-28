import type { Element } from "../generated/Element";

/** Elements a formula may have, as in `C1- H N O S2 Cl0-3`: a number limits an element, `a-b` gives both ends. */
export function readElements(text: string): Element[] | null {
  const list: Element[] = [];
  for (const part of text.split(/[\s,;]+/).filter(Boolean)) {
    const found = part.match(/^([A-Z][a-z]?)(?:(\d+)(?:[-–](\d*))?)?$/);
    if (!found) return null;
    const [, element = "", from, to] = found;
    // A single number is the most there may be.
    if (from === undefined) list.push({ element, min: 0, max: null });
    else if (to === undefined) list.push({ element, min: 0, max: Number(from) });
    else list.push({ element, min: Number(from), max: to === "" ? null : Number(to) });
  }
  return list.length > 0 ? list : null;
}
