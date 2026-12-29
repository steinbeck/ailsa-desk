/** Correlations as a list, and what one choice stands for in all the other places. */
import { expect, test, vi } from "vitest";
import type { Entity } from "../src/generated/Entity";
import type { Link } from "../src/generated/Link";

vi.hoisted(() => vi.stubGlobal("document", { documentElement: { lang: "" } }));
vi.mock("../src/core/transport", () => ({ shell: {} }));
vi.mock("../src/core/client", () => ({
  request: async () => null,
  run: async () => null,
  onEvent: () => {},
  onClosed: () => {},
  Refused: class {},
}));

const { chosenLinks, endsOf, grounds, rowsOf, sorted } = await import("../src/core/links");
const { related } = await import("../src/core/selection");
const { applyLanguage } = await import("../src/i18n");
applyLanguage("en");

const measured = (n: number) => ({ en: `${n} × noise`, de: `${n} × Rauschen` });
const link = (id: string, more: Partial<Link>): Entity =>
  ({
    type: "link",
    id,
    kind: "hmbc",
    peak: null,
    a: ["a1"],
    b: ["a2"],
    status: "used",
    reach: null,
    basis: measured(20),
    origin: { from: "computed", by: "x", with: "" },
    ...more,
  }) as Entity;
const atom = (id: string, label: string, peak: string | null = null) =>
  ({ type: "atom", id, label, peak, shift: 20, proton_shifts: [1] }) as unknown as Entity;
const peak = (id: string, at: number[], snr: number) =>
  ({ type: "peak", id, spectrum: "s", at, snr }) as unknown as Entity;
const things: Entity[] = [
  atom("a1", "C10", "p1"),
  atom("a2", "C2", "p2"),
  atom("a3", "C3"),
  peak("p1", [30], 90),
  peak("p2", [50], 80),
  peak("x1", [30, 2], 40),
  peak("x2", [120, 1], 9),
  peak("x3", [2, 1], 60),
  link("l1", { peak: "x1" }),
  link("l2", { peak: "x2", a: ["a2"], b: ["a1", "a3"], status: "held", origin: { from: "human" } }),
  link("l3", { peak: "x3", kind: "cosy", a: ["a3"], b: ["a2"], status: "rejected" }),
  link("l4", { kind: "one_bond", a: ["a2"], b: ["a2"] }),
  { type: "range", id: "r1", spectrum: "h", from: 2, to: 1, atoms: ["a2"] } as unknown as Entity,
];
const entities = new Map(things.map(e => [e.id, e]));
const links = things.filter(e => e.type === "link") as (Entity & Link)[];
const order = (by: Parameters<typeof sorted>[1]["by"], down = false) =>
  sorted(rowsOf(links, entities), { by, down }, entities).map(r => r.link.id);

test("each column sorts by what it shows, and the other way round", () => {
  expect(order("kind")).toEqual(["l4", "l2", "l1", "l3"]);
  // Shifts fall as in the spectrum; what has no signal comes last.
  expect(order("signal")).toEqual(["l2", "l1", "l3", "l4"]);
  expect(order("snr")).toEqual(["l3", "l1", "l2", "l4"]);
  // By the number in the name: C2 before C10.
  expect(order("atoms")).toEqual(["l4", "l2", "l3", "l1"]);
  expect(order("status")).toEqual(["l4", "l1", "l2", "l3"]);
  expect(order("signal", true)).toEqual(["l4", "l3", "l1", "l2"]);
});

test("ends are named by what couples, and several names mean one of them", () => {
  expect(links.map(l => endsOf(l, entities))).toEqual(["C10 – H-C2", "C2 – H-C10 / H-C3", "H-C3 – H-C2", "C2 – H-C2"]);
});

test("a correlation is chosen by itself or by its cross-peak, not by an atom", () => {
  expect(chosenLinks(["l1", "x2", "a3", "p1"], entities).map(l => l.id)).toEqual(["l1", "l2"]);
  expect(chosenLinks(["l1", "x1"], entities)).toHaveLength(1);
});

test("a reason and the measurement are told apart", () => {
  const first = links[0] as Link;
  expect(grounds(first)).toEqual({ reason: "", measured: "20 × noise" });
  const judged = { ...first, basis: { en: "too weak", de: "too weak" }, measured: measured(20) };
  expect(grounds(judged)).toEqual({ reason: "too weak", measured: "20 × noise" });
  expect(grounds({ ...first, basis: { en: "", de: "" } })).toEqual({ reason: "", measured: "" });
});

test("one choice stands for its signals in every spectrum", () => {
  const all = (id: string) => [...related([id], entities)].sort();
  expect(all("l1")).toEqual(["a1", "a2", "l1", "p1", "p2", "r1", "x1"]);
  expect(all("a2")).toEqual(["a2", "p2", "r1"]);
  expect(all("r1")).toEqual(["a2", "p2", "r1"]);
  expect(all("x1")).toEqual(["a1", "a2", "l1", "p1", "p2", "r1", "x1"]);
});
