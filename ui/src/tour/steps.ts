/**
 * The steps of the tour, tied to the state of the case: a step is done when the project says so, no matter how the user got
 * there. The numbers come from the project as well.
 */
import type { Side } from "../around/layout";
import { act } from "../core/actionList";
import { useCandidates } from "../core/candidates";
import { request, run } from "../core/client";
import { parseFormula } from "../core/formula";
import { attempt } from "../core/notice";
import { allOf, useProject } from "../core/project";
import { pick, pickMany, useSelection } from "../core/selection";
import { goTo, useStage, type View } from "../core/stage";
import type { Atom } from "../generated/Atom";
import type { Link } from "../generated/Link";
import { ppm } from "../i18n";
import { show } from "../spectrum/views";

export interface TourStep {
  /** Part of the keys of its texts: `tour.<name>.title`. */
  name: string;
  /** View and side column it needs. */
  view?: View;
  side?: Side;
  /** The question of the guide it stands for, by the beginning of its key; its buttons then belong to the step. */
  asks?: string;
  /** What to point at now: a selector, or nothing. */
  target: () => string | null;
  done: () => boolean;
  /** Values for the text shown afterwards. */
  values?: () => Record<string, string | number>;
  /** Does what the step asks for. */
  perform: () => Promise<unknown>;
}

export const FORMULA = "C14H18O2";

const entities = () => useProject.getState().entities;
const atoms = () => allOf(entities(), "atom");
const at = (shift: number): Atom | undefined => atoms().find(a => a.shift !== null && Math.abs(a.shift - shift) < 0.06);
const oxygen = (n: number): Atom | undefined => atoms().filter(a => a.element === "O")[n];
const bonded = (a: Atom | undefined, b: Atom | undefined) =>
  a !== undefined &&
  b !== undefined &&
  allOf(entities(), "bond").some(x => (x.a === a.id && x.b === b.id) || (x.a === b.id && x.b === a.id));

function carbonPeaks() {
  const carbon = allOf(entities(), "spectrum").find(s => s.kind === "carbon");
  return allOf(entities(), "peak").filter(p => p.spectrum === carbon?.id);
}

const linksOf = (kind: "cosy" | "hmbc") => allOf(entities(), "link").filter(l => l.kind === kind);

/** The correlation of a carbon with the protons on another one. */
function link(carbon: number, protonsOn: number): Link | undefined {
  const [a, b] = [at(carbon), at(protonsOn)];
  if (!a || !b) return undefined;
  const all = linksOf("hmbc").filter(l => l.a.length === 1 && l.a[0] === a.id && l.b.includes(b.id));
  // Weak ones are the subject here; there is only one for each pair of the tour.
  return all.sort((x, y) => x.b.length - y.b.length)[0];
}
const TRAP = [107.2, 29.43] as const;
const METHYL = [163.11, 17.83] as const;

function found(): number | null {
  const state = useProject.getState().live?.state;
  return state?.is === "done" ? state.structures : null;
}
const n = () => ({ n: found() ?? "…" });
const best = (i: number) => useCandidates.getState().list?.items[i];
const digits = (value: number | null | undefined) => (value == null ? "…" : ppm(value, 1));

/** Rows and columns of the table of correlations are found by the names people read there. */
function cell(carbon: number, protonsOn: number): string | null {
  const [a, b] = [at(carbon), at(protonsOn)];
  if (!a || !b || a.shift === null) return null;
  const name = `${ppm(a.shift)} / ${b.proton_shifts.map(s => ppm(s)).join(", ")}:`;
  return `[role=gridcell][aria-label^="${name}"]`;
}

const guide = ".guide .button.primary";
const isPicked = (l: Link | undefined) => l !== undefined && useSelection.getState().picked.has(l.id);

/** Points at the tab, then at the cell, then at the button. */
function inTable(place: readonly [number, number], button: string): string | null {
  if (useStage.getState().view !== "links") return '.view-list [role=tab][data-key="links"]';
  return isPicked(link(...place)) ? `.link-actions ${button}` : cell(...place);
}

export const STEPS: readonly TourStep[] = [
  {
    name: "formula",
    view: "spectra",
    side: "left",
    target: () => ".formula",
    done: () => {
      const sample = entities().get("sample");
      const counts = sample?.type === "sample" ? parseFormula(sample.formula) : null;
      return counts?.get("C") === 14 && counts.get("H") === 18 && counts.get("O") === 2;
    },
    perform: () => attempt(run("sample.set", { formula: FORMULA })),
  },
  {
    name: "pick",
    asks: "pick",
    view: "spectra",
    target: () => guide,
    done: () => carbonPeaks().length > 0,
    perform: async () => {
      const carbon = allOf(entities(), "spectrum").find(s => s.kind === "carbon");
      if (carbon) await attempt(run("peaks.pick", { spectrum: carbon.id, min_snr: 8 }));
    },
  },
  {
    name: "impurity",
    asks: "surplus",
    view: "spectra",
    target: () => guide,
    done: () => carbonPeaks().length > 0 && carbonPeaks().filter(p => p.role === "signal").length === 14,
    perform: async () => {
      const grease = carbonPeaks().filter(p => Math.abs((p.at[0] ?? 0) - 29.71) < 0.06);
      await attempt(run("peaks.set_role", { peaks: grease.map(p => p.id), role: "impurity" }));
    },
  },
  {
    name: "atoms",
    asks: "atoms",
    side: "left",
    target: () => guide,
    done: () => atoms().length >= 16,
    perform: () => attempt(run("atoms.propose", {})),
  },
  {
    name: "cosy",
    asks: "links cosy",
    target: () => guide,
    done: () => linksOf("cosy").length > 0,
    values: () => ({ n: linksOf("cosy").length, held: linksOf("cosy").filter(l => l.status === "held").length }),
    perform: () => propose("cosy"),
  },
  {
    name: "hmbc",
    asks: "links hmbc",
    side: "right",
    target: () => (linksOf("hmbc").length > 0 ? ".remains-number" : guide),
    done: () => linksOf("hmbc").length > 0 && found() !== null,
    values: n,
    perform: () => propose("hmbc"),
  },
  {
    name: "carbonyl",
    asks: "carbonyl",
    target: () => guide,
    done: () => bonded(at(199.95), oxygen(0)) && found() !== null,
    values: n,
    perform: () => join(199.95, 0),
  },
  {
    name: "oxygen",
    side: "left",
    target: () => {
      const [carbon, other] = bonded(at(142.8), oxygen(1)) ? [at(163.11), oxygen(1)] : [at(142.8), oxygen(1)];
      const lit = (a: Atom | undefined) => document.querySelector(`[data-atom="${a?.id}"][data-lit]`) !== null;
      if (document.querySelector(".bond-bar .primary")) return ".bond-bar .button";
      return `[data-atom="${lit(carbon) ? other?.id : carbon?.id}"]`;
    },
    done: () => bonded(at(142.8), oxygen(1)) && bonded(at(163.11), oxygen(1)) && found() !== null,
    values: n,
    perform: async () => {
      await join(142.8, 1);
      await join(163.11, 1);
    },
  },
  {
    name: "compare",
    target: () => (useStage.getState().view === "compare" ? null : '.view-list [role=tab][data-key="compare"]'),
    // Without the chemistry part there is nothing to compare; the tour goes on all the same.
    done: () =>
      useStage.getState().view === "compare" && (best(1) !== undefined || useCandidates.getState().failure !== null),
    values: () => ({
      best: digits(best(0)?.mean),
      second: digits(best(1)?.mean),
      largest: digits(best(1)?.largest),
    }),
    perform: async () => goTo("compare"),
  },
  {
    name: "trap",
    side: "right",
    target: () => inTable(TRAP, ".button:nth-child(1)"),
    done: () => link(...TRAP)?.status === "used" && found() !== null,
    values: () => ({ mean: digits(best(0)?.mean), largest: digits(best(0)?.largest) }),
    perform: async () => {
      goTo("links");
      await setLink(TRAP, { status: "used" });
    },
  },
  {
    name: "undo",
    side: "right",
    target: () => ".bar .button:first-child",
    done: () => link(...TRAP)?.status !== "used" && found() !== null,
    values: n,
    perform: async () => (link(...TRAP)?.status === "used" ? attempt(request("undo")) : null),
  },
  {
    name: "methyl",
    side: "right",
    target: () => inTable(METHYL, ".button:nth-child(1)"),
    done: () => link(...METHYL)?.status === "used" && found() !== null,
    perform: async () => {
      goTo("links");
      await setLink(METHYL, { status: "used" });
    },
  },
  {
    name: "four",
    side: "right",
    target: () => inTable(METHYL, ".button:last-child"),
    done: () => {
      const l = link(...METHYL);
      return l?.status === "used" && l.reach?.[1] === 4 && found() !== null;
    },
    values: () => ({ mean: digits(best(0)?.mean) }),
    perform: async () => {
      goTo("links");
      await setLink(METHYL, { status: "used", reach: [2, 4] });
    },
  },
  {
    name: "doubts",
    side: "right",
    target: () => (useStage.getState().view === "doubts" ? null : '.view-list [role=tab][data-key="doubts"]'),
    done: () => useStage.getState().view === "doubts",
    perform: async () => goTo("doubts"),
  },
  { name: "end", target: () => null, done: () => true, perform: async () => null },
];

async function propose(kind: "cosy" | "hmbc"): Promise<void> {
  const spectrum = allOf(entities(), "spectrum").find(s => s.kind === kind);
  if (!spectrum) return;
  await attempt(run("links.propose", { spectrum: spectrum.id, tolerance_indirect: 0, tolerance_proton: 0 }));
  show(spectrum.id, false);
}

async function join(shift: number, nth: number): Promise<void> {
  const [a, b] = [at(shift), oxygen(nth)];
  if (!a || !b || bonded(a, b)) return;
  pickMany([a.id, b.id]);
  if (b.hybrid.allowed.length > 1 && nth === 0) await attempt(run("atoms.set", { atom: b.id, hybrid: ["sp2"] }));
  act("bond.join");
}

async function setLink(place: readonly [number, number], change: { status: "used"; reach?: [number, number] }) {
  const l = link(...place);
  if (!l) return;
  pick(l.id);
  await attempt(run("links.set", { links: [l.id], ...change }));
}
