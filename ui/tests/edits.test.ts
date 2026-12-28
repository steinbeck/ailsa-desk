import { expect, test } from "vitest";
import {
  AROMATIC,
  addAtom,
  addRing,
  asStructure,
  connect,
  type Drawn,
  filled,
  fromCandidate,
  grow,
  LENGTH,
  NOTHING,
  overfull,
  pieces,
  remove,
  setAtom,
  setElement,
  stepTo,
} from "../src/molecule/edits";

const single = () => 1;
const start = addAtom(NOTHING, "C", { x: 0, y: 0 });
const bonds = (d: Drawn) => d.bonds.map(b => `${b.a}-${b.b}:${b.order}`).join(" ");
const lengths = (d: Drawn) =>
  d.bonds.map(({ a, b }) => {
    const [p, q] = [d.atoms[a], d.atoms[b]];
    return p && q ? Math.hypot(p.x - q.x, p.y - q.y) : 0;
  });
/** The two atoms nearest to each other. */
const closest = (d: Drawn) =>
  Math.min(...d.atoms.flatMap((p, i) => d.atoms.slice(i + 1).map(q => Math.hypot(p.x - q.x, p.y - q.y))));

test("a chain grows in a zigzag, a triple bond straight", () => {
  let chain = start;
  for (let i = 0; i < 4; i++) chain = grow(chain, i, 1);
  expect(bonds(chain)).toBe("0-1:1 1-2:1 2-3:1 3-4:1");
  expect(lengths(chain).every(l => Math.abs(l - LENGTH) < 1e-9)).toBe(true);
  const [a, , c] = chain.atoms;
  expect(Math.hypot((c?.x ?? 0) - (a?.x ?? 0), (c?.y ?? 0) - (a?.y ?? 0))).toBeCloseTo(LENGTH * Math.sqrt(3), 6);
  expect(chain.atoms[4]?.x).toBeCloseTo(4 * LENGTH * Math.cos(Math.PI / 6), 6);
  const alkyne = grow(grow(start, 0, 1), 1, 3);
  const [p, , r] = alkyne.atoms;
  expect(Math.hypot((r?.x ?? 0) - (p?.x ?? 0), (r?.y ?? 0) - (p?.y ?? 0))).toBeCloseTo(2 * LENGTH, 6);
});

test("rings: free, on an atom, fused, and closed onto atoms that are there", () => {
  for (const size of [3, 4, 5, 6]) {
    const ring = addRing(NOTHING, size, { x: 1, y: 1 }, single);
    expect([ring.atoms.length, ring.bonds.length]).toEqual([size, size]);
    expect(lengths(ring).every(l => Math.abs(l - LENGTH) < 1e-9)).toBe(true);
  }
  const six = addRing(NOTHING, 6, { x: 0, y: 0 }, single);
  const spiro = addRing(six, 5, { atom: 2 }, single);
  expect([spiro.atoms.length, spiro.bonds.length]).toEqual([10, 11]);
  // On every bond the second ring lies outside the first.
  for (let bond = 0; bond < 6; bond++) {
    const fused = addRing(six, 6, { bond }, single);
    expect([fused.atoms.length, fused.bonds.length]).toEqual([10, 11]);
    expect(closest(fused)).toBeCloseTo(LENGTH, 6);
  }
  // Three rings around one atom: phenalene has 13 atoms and 15 bonds.
  const two = addRing(six, 6, { bond: 0 }, single);
  const corner = [0, 1].find(i => two.bonds.filter(b => b.a === i || b.b === i).length === 3) as number;
  const outer = two.bonds.findIndex((b, i) => i > 0 && i < 6 && (b.a === corner || b.b === corner));
  const three = addRing(two, 6, { bond: outer }, single);
  expect([three.atoms.length, three.bonds.length]).toEqual([13, 15]);
});

test("an aromatic ring makes its carbons sp2, also the shared ones", () => {
  const six = addRing(NOTHING, 6, { x: 0, y: 0 }, single);
  const fused = addRing(six, 6, { bond: 0 }, () => AROMATIC);
  expect(fused.bonds.filter(b => b.order === AROMATIC)).toHaveLength(6);
  expect(fused.atoms.filter(a => a.hybrid[0] === "sp2")).toHaveLength(6);
});

test("removing an atom takes its bonds and moves the numbers of the others", () => {
  const chain = grow(grow(grow(start, 0, 1), 1, 2), 2, 1);
  const cut = remove(chain, { atom: 1 });
  expect(bonds(cut)).toBe("1-2:1");
  expect(pieces(cut)).toBe(2);
  expect(pieces(connect(cut, 0, 1, 1))).toBe(1);
  expect(bonds(remove(chain, { bond: 1 }))).toBe("0-1:1 2-3:1");
});

test("another element forgets what was said about the old one", () => {
  const said = setAtom(start, 0, { hydrogens: [3], hybrid: ["sp3"], is: "a1" });
  expect(setElement(said, 0, "C")).toBe(said);
  expect(setElement(said, 0, "N").atoms[0]).toMatchObject({ element: "N", hydrogens: [], hybrid: [], is: null });
});

test("arrow keys reach every atom of a ring and stay where nothing follows", () => {
  const six = addRing(NOTHING, 6, { x: 0, y: 0 }, single);
  const reached = new Set<string>();
  const open: Parameters<typeof stepTo>[1][] = [{ atom: 0 }];
  while (open.length > 0) {
    const at = open.pop() as (typeof open)[number];
    if (reached.has(JSON.stringify(at))) continue;
    reached.add(JSON.stringify(at));
    for (const [x, y] of [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ] as const)
      open.push(stepTo(six, at, { x, y }));
  }
  expect(reached.size).toBe(12);
  expect(stepTo(start, { atom: 0 }, { x: 1, y: 0 })).toEqual({ atom: 0 });
});

test("hydrogens fill whole structures, and too many bonds are noticed", () => {
  // Nitrobenzene with charges
  let d = addRing(NOTHING, 6, { x: 0, y: 0 }, k => 1 + (k % 2));
  d = setElement(grow(d, 0, 1), 6, "N");
  d = setElement(grow(d, 6, 2), 7, "O");
  d = setElement(grow(d, 6, 1), 8, "O");
  expect(overfull(d, 6)).toBe(false);
  d = setAtom(setAtom(d, 6, { charge: 1 }), 8, { charge: -1 });
  const { atoms } = asStructure(d);
  expect(atoms.map(a => `${a.element}${a.h}${a.charge || ""}`).join(" ")).toBe("C0 C1 C1 C1 C1 C1 N01 O0 O0-1");
  const five = [1, 1, 1, 1].reduce(o => grow(o, 0, 1), start);
  expect([overfull(five, 0), overfull(grow(five, 0, 1), 0)]).toEqual([false, true]);
  // What a candidate says can be drawn on: the same structure comes back.
  const known = fromCandidate({ atoms: d.atoms.map(a => ({ ...a, charge: a.charge ?? 0 })), bonds: d.bonds } as never);
  expect(asStructure(known)).toEqual(asStructure(d));
  // The shared carbons of naphthalene have three aromatic bonds, and that is all right.
  const naphthalene = addRing(
    addRing(NOTHING, 6, { x: 0, y: 0 }, () => AROMATIC),
    6,
    { bond: 0 },
    () => AROMATIC,
  );
  expect(naphthalene.atoms.some((_, i) => overfull(naphthalene, i))).toBe(false);
  expect(filled(naphthalene, 0)).toBe(0);
});
