/**
 * What can be done to a drawn fragment or structure. Every function gives a new drawing and leaves the old one as it was.
 * Coordinates as in the core: y points up, a bond is 1.5 long.
 */
import type { Candidate } from "../generated/Candidate";
import type { FragmentAtom } from "../generated/FragmentAtom";
import type { FragmentBond } from "../generated/FragmentBond";
import { neighbours, type Point } from "./draw";

/** `charge` only in whole structures. */
export type DrawnAtom = FragmentAtom & { charge?: number };
export interface Drawn {
  atoms: readonly DrawnAtom[];
  bonds: readonly FragmentBond[];
}
/** An atom or a bond, by its position in the list. */
export type Place = { atom: number } | { bond: number };

export const LENGTH = 1.5;
export const NOTHING: Drawn = { atoms: [], bonds: [] };
/** Orders of a bond beside 1, 2 and 3. */
export const ANY = 0;
export const AROMATIC = 4;

function fresh(element: string, at: Point): DrawnAtom {
  return { element, hybrid: [], hydrogens: [], is: null, x: at.x, y: at.y };
}

const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);
const toward = (from: Point, angle: number, length = LENGTH): Point => ({
  x: from.x + Math.cos(angle) * length,
  y: from.y + Math.sin(angle) * length,
});

export function addAtom(d: Drawn, element: string, at: Point): Drawn {
  return { ...d, atoms: [...d.atoms, fresh(element, at)] };
}

/** Where the next bond of an atom goes: a zigzag at the end of a chain, else the middle of the widest gap. */
export function freeAngle(d: Drawn, atom: number, order = 1): number {
  const at = d.atoms[atom] as DrawnAtom;
  const bonds = d.bonds.filter(b => b.a === atom || b.b === atom);
  const angles = bonds
    .map(b => d.atoms[b.a === atom ? b.b : b.a] as DrawnAtom)
    .map(o => Math.atan2(o.y - at.y, o.x - at.x))
    .sort((a, b) => a - b);
  const [first] = angles;
  if (first === undefined) return Math.PI / 6;
  if (angles.length === 1) {
    const straight = order === 3 || bonds[0]?.order === 3 || (order === 2 && bonds[0]?.order === 2);
    if (straight) return first + Math.PI;
    const room = (angle: number) => Math.min(...d.atoms.map(o => distance(o, toward(at, angle))));
    const [left, right] = [first + (2 * Math.PI) / 3, first - (2 * Math.PI) / 3];
    // On equal terms to the right, as people write.
    const more = room(left) - room(right);
    return (Math.abs(more) > 1e-6 ? more : Math.cos(left) - Math.cos(right)) > 0 ? left : right;
  }
  let [best, widest] = [0, 0];
  angles.forEach((angle, i) => {
    const gap = (angles[i + 1] ?? first + 2 * Math.PI) - angle;
    if (gap > widest + 1e-6) [best, widest] = [angle + gap / 2, gap];
  });
  return best;
}

/** A new atom bonded to an old one; it is the last of the result. */
export function grow(d: Drawn, from: number, order: number, element = "C", angle = freeAngle(d, from, order)): Drawn {
  const atom = fresh(element, toward(d.atoms[from] as DrawnAtom, angle));
  return { atoms: [...d.atoms, atom], bonds: [...d.bonds, { a: from, b: d.atoms.length, order }] };
}

export function connect(d: Drawn, a: number, b: number, order: number): Drawn {
  if (a === b) return d;
  const there = d.bonds.findIndex(o => (o.a === a && o.b === b) || (o.a === b && o.b === a));
  return there < 0 ? { ...d, bonds: [...d.bonds, { a, b, order }] } : setOrder(d, there, order);
}

export function setOrder(d: Drawn, bond: number, order: number): Drawn {
  return { ...d, bonds: d.bonds.map((b, i) => (i === bond ? { ...b, order } : b)) };
}

export function setAtom(d: Drawn, atom: number, change: Partial<DrawnAtom>): Drawn {
  return { ...d, atoms: d.atoms.map((a, i) => (i === atom ? { ...a, ...change } : a)) };
}

/** Another element: what was said about hydrogens, hybridisation and signal was said about the old one. */
export function setElement(d: Drawn, atom: number, element: string): Drawn {
  if (d.atoms[atom]?.element === element) return d;
  return setAtom(d, atom, {
    element,
    hydrogens: [],
    hybrid: [],
    is: null,
    ...(d.atoms[atom]?.charge && { charge: 0 }),
  });
}

export function remove(d: Drawn, place: Place): Drawn {
  if ("bond" in place) return { ...d, bonds: d.bonds.filter((_, i) => i !== place.bond) };
  const shift = (i: number) => (i > place.atom ? i - 1 : i);
  return {
    atoms: d.atoms.filter((_, i) => i !== place.atom),
    bonds: d.bonds
      .filter(b => b.a !== place.atom && b.b !== place.atom)
      .map(b => ({ ...b, a: shift(b.a), b: shift(b.b) })),
  };
}

/** Puts a ring on an atom, on a bond or into free space. Corners that meet atoms become these atoms. */
export function addRing(d: Drawn, size: number, on: Place | Point, orders: (k: number) => number): Drawn {
  const half = Math.PI / size;
  const corners: Point[] = [];
  if ("bond" in on) {
    const bond = d.bonds[on.bond] as FragmentBond;
    const [a, b] = [d.atoms[bond.a] as DrawnAtom, d.atoms[bond.b] as DrawnAtom];
    // The side with fewer neighbours; `turn` is the way around the ring from a to b.
    const side = d.atoms.reduce((sum, o, i) => {
      const touches = d.bonds.some(c => (c.a === i || c.b === i) && [c.a, c.b].some(e => e === bond.a || e === bond.b));
      return touches ? sum + Math.sign(cross(a, b, o)) : sum;
    }, 0);
    const turn = side > 0 ? 1 : -1;
    let angle = Math.atan2(b.y - a.y, b.x - a.x);
    let at: Point = b;
    corners.push(a, b);
    for (let k = 2; k < size; k++) {
      angle -= turn * 2 * half;
      at = toward(at, angle, distance(a, b));
      corners.push(at);
    }
  } else {
    const radius = LENGTH / 2 / Math.sin(half);
    const from = "atom" in on ? (d.atoms[on.atom] as DrawnAtom) : null;
    const out = "atom" in on ? freeAngle(d, on.atom) : -Math.PI / 2;
    const centre = from ? toward(from, out, radius) : (on as Point);
    for (let k = 0; k < size; k++) corners.push(toward(centre, out + Math.PI + 2 * half * k, radius));
  }
  let next = d;
  const ring = corners.map(corner => {
    const there = next.atoms.findIndex(a => distance(a, corner) < LENGTH * 0.3);
    if (there >= 0) return there;
    next = addAtom(next, "C", corner);
    return next.atoms.length - 1;
  });
  ring.forEach((atom, k) => {
    const to = ring[(k + 1) % size] as number;
    const known = next.bonds.some(b => (b.a === atom && b.b === to) || (b.b === atom && b.a === to));
    // A bond that is there keeps its order, unless the whole ring becomes aromatic.
    if (!known || orders(k) === AROMATIC) next = connect(next, atom, to, orders(k));
    if (orders(k) === AROMATIC && next.atoms[atom]?.element === "C") next = setAtom(next, atom, { hybrid: ["sp2"] });
  });
  return next;
}

function cross(a: Point, b: Point, o: Point): number {
  const value = (b.x - a.x) * (o.y - a.y) - (b.y - a.y) * (o.x - a.x);
  return Math.abs(value) < 1e-6 ? 0 : value;
}

export function placeOf(d: Drawn, place: Place): Point {
  if ("atom" in place) return d.atoms[place.atom] ?? { x: 0, y: 0 };
  const bond = d.bonds[place.bond];
  const [a, b] = [d.atoms[bond?.a ?? -1], d.atoms[bond?.b ?? -1]];
  return a && b ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } : { x: 0, y: 0 };
}

export function exists(d: Drawn, place: Place | null): place is Place {
  if (!place) return false;
  return "atom" in place ? place.atom < d.atoms.length : place.bond < d.bonds.length;
}

/** The nearest atom or bond in a direction (arrow keys), or the place itself if there is none. */
export function stepTo(d: Drawn, from: Place, direction: Point): Place {
  const start = placeOf(d, from);
  const all: Place[] = [...d.atoms.map((_, atom) => ({ atom })), ...d.bonds.map((_, bond) => ({ bond }))];
  let [best, least] = [from, Number.POSITIVE_INFINITY];
  for (const place of all) {
    const p = placeOf(d, place);
    const length = distance(start, p);
    const along = (p.x - start.x) * direction.x + (p.y - start.y) * direction.y;
    if (length < 1e-6 || along / length < 0.35) continue;
    const cost = length / (along / length) ** 2;
    if (cost < least - 1e-6) [best, least] = [place, cost];
  }
  return best;
}

export function pieces(d: Drawn): number {
  const near = neighbours(d.atoms.length, d.bonds);
  const seen = new Set<number>();
  let count = 0;
  for (let i = 0; i < d.atoms.length; i++) {
    if (seen.has(i)) continue;
    count++;
    const open = [i];
    while (open.length > 0) {
      const at = open.pop() as number;
      if (seen.has(at)) continue;
      seen.add(at);
      open.push(...(near[at] ?? []));
    }
  }
  return count;
}

/** Usual numbers of bonds, by charge where it matters. */
const VALENCE: Record<string, number[]> = {
  C: [4],
  N: [3, 5],
  O: [2],
  S: [2, 4, 6],
  P: [3, 5],
  Si: [4],
  B: [3],
  F: [1],
  Cl: [1],
  Br: [1],
  I: [1],
};

function valences({ element, charge = 0 }: DrawnAtom): number[] | undefined {
  const usual = VALENCE[element];
  if (!usual || charge === 0) return usual;
  // N⁺ has one bond more than N, O⁻ one less than O, a carbon with either charge one less.
  const more = element === "C" || element === "Si" ? -Math.abs(charge) : element === "B" ? -charge : charge;
  return [(usual[0] as number) + more];
}

function bondSum(d: Drawn, atom: number): number {
  const orders = d.bonds.filter(b => b.a === atom || b.b === atom).map(b => b.order);
  const aromatic = orders.filter(o => o === AROMATIC).length;
  // Two bonds of an aromatic ring need two or three valences; the O of a furan has only two.
  return orders.reduce((sum, o) => sum + (o === ANY || o === AROMATIC ? 1 : o), 0) + (aromatic > 2 ? 1 : 0);
}

/** More bonds and hydrogens than the element can have. */
export function overfull(d: Drawn, atom: number): boolean {
  const it = d.atoms[atom];
  const most = it && valences(it)?.at(-1);
  if (!it || most === undefined) return false;
  return bondSum(d, atom) + (it.hydrogens.length > 0 ? Math.min(...it.hydrogens) : 0) > most;
}

/** Hydrogens that fill up an atom of a whole structure. */
export function filled(d: Drawn, atom: number): number {
  const it = d.atoms[atom];
  const sum = bondSum(d, atom);
  const valence = (it && valences(it))?.find(v => v >= sum);
  return valence === undefined ? 0 : valence - sum;
}

/** A whole structure as the core and the chemistry service read it. */
export function asStructure(d: Drawn) {
  return {
    atoms: d.atoms.map((a, id) => ({ id, element: a.element, h: filled(d, id), charge: a.charge ?? 0 })),
    bonds: d.bonds.map(({ a, b, order }) => ({ a, b, order })),
  };
}

/** A structure that is there already, to go on drawing from it. */
export function fromCandidate({ atoms, bonds }: Candidate): Drawn {
  return {
    atoms: atoms.map(({ element, x, y, charge }) => ({ ...fresh(element, { x, y }), charge })),
    bonds: bonds.map(({ a, b, order }) => ({ a, b, order })),
  };
}
