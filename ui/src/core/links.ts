/** Correlations as people choose, judge and list them. */
import type { Entity } from "../generated/Entity";
import type { Link } from "../generated/Link";
import type { LinkStatus } from "../generated/LinkStatus";
import { said, tr } from "../i18n";
import { run } from "./client";
import { attempt } from "./notice";

type Entities = ReadonlyMap<string, Entity>;

/** Those that were picked themselves or by their cross-peak; an atom stands for many and is no choice of one of them. */
export function chosenLinks(picked: Iterable<string>, entities: Entities): Link[] {
  const found = new Map<string, Link>();
  for (const id of picked) {
    const entity = entities.get(id);
    if (entity?.type === "link") found.set(id, entity);
    if (entity?.type !== "peak" || entity.at.length < 2) continue;
    for (const other of entities.values()) if (other.type === "link" && other.peak === id) found.set(other.id, other);
  }
  return [...found.values()];
}

/** Uses, holds back or rejects; without a status only the reason is written down. True if it was done. */
export async function judge(links: readonly Link[], status: LinkStatus | null, why = ""): Promise<boolean> {
  if (links.length === 0) return false;
  const reason = why.trim();
  const done = await attempt(run("links.set", { links: links.map(l => l.id), status }, reason || undefined));
  return done !== null;
}

export function usualReach(link: Link): boolean {
  return link.reach === null || link.reach[1] <= 3;
}

/**
 * The reach a press on the button gives: one bond more than usual, or back to the usual one. HMBC spans two or three bonds,
 * COSY three. Null where there is no such choice: nothing chosen, several kinds, or a direct bond.
 */
export function allowReach(links: readonly Link[]): [number, number] | null {
  const [first] = links;
  if (!first || first.kind === "one_bond" || links.some(l => l.kind !== first.kind)) return null;
  return [first.kind === "cosy" ? 3 : 2, links.every(usualReach) ? 4 : 3];
}

/** What somebody gave as a reason, and what was measured. A reason is the same in both languages, sentences of the app are not. */
export function grounds({ basis, measured }: Link): { reason: string; measured: string } {
  const written = basis.en !== "" && basis.en === basis.de;
  return written
    ? { reason: basis.en, measured: measured ? said(measured) : "" }
    : { reason: "", measured: said(basis) };
}

/** `C4 – H-C3`: which atoms, and where it is their protons that couple. Several names: one of these. */
export function endsOf(link: Link, entities: Entities): string {
  const names = (ids: readonly string[], protons: boolean) =>
    ids
      .map(id => {
        const atom = entities.get(id);
        return atom?.type === "atom" ? `${protons ? "H-" : ""}${atom.label}` : "?";
      })
      .join(" / ");
  return `${names(link.a, link.kind === "cosy")} – ${names(link.b, true)}`;
}

export const COLUMNS = ["kind", "signal", "snr", "atoms", "status", "origin"] as const;
export type Column = (typeof COLUMNS)[number];
export interface Order {
  by: Column;
  down: boolean;
}

export interface Row {
  link: Link;
  /** Position of the cross-peak, indirect axis first; none if the correlation was entered without one. */
  at: readonly number[] | null;
  snr: number | null;
  ends: string;
  origin: string;
}

const KINDS = ["one_bond", "hmbc", "cosy"];
const STATES = ["used", "held", "rejected"];

export function rowsOf(links: readonly Link[], entities: Entities): Row[] {
  return links.map(link => {
    const peak = link.peak ? entities.get(link.peak) : undefined;
    const found = peak?.type === "peak" ? peak : null;
    const from = link.origin.from;
    const origin =
      from === "human"
        ? tr("links.by.human")
        : from === "ai"
          ? tr("links.by.ai")
          : tr(from === "computed" ? "links.by.app" : "links.by.file");
    return { link, at: found?.at ?? null, snr: found?.snr ?? null, ends: endsOf(link, entities), origin };
  });
}

/** Numbers of one row to compare with another; the first that differs decides. */
function keys({ link, at, snr, ends, origin }: Row, by: Column, entities: Entities): (number | string)[] {
  // Without a place it comes last, and shifts fall as in the spectrum.
  const signal = [-(at?.[0] ?? -1e9), -(at?.[1] ?? -1e9)];
  const kind = KINDS.indexOf(link.kind);
  switch (by) {
    case "kind":
      return [kind, ...signal];
    case "signal":
      return [...signal, kind];
    case "snr":
      return [-(snr ?? -1), kind, ...signal];
    case "atoms": {
      // By the number in the name, so that C10 does not come before C2.
      const number = (id: string | undefined) => {
        const atom = id ? entities.get(id) : undefined;
        return atom?.type === "atom" ? Number(/\d+/.exec(atom.label)?.[0] ?? 1e6) : 1e6;
      };
      return [number(link.a[0]), number(link.b[0]), kind, ends];
    }
    case "status":
      return [STATES.indexOf(link.status), kind, ...signal];
    case "origin":
      return [origin, kind, ...signal];
  }
}

export function sorted(rows: readonly Row[], { by, down }: Order, entities: Entities): Row[] {
  const known = new Map(rows.map(r => [r, keys(r, by, entities)]));
  const compare = (a: Row, b: Row) => {
    const [p, q] = [known.get(a) ?? [], known.get(b) ?? []];
    for (const [i, x] of p.entries()) {
      const y = q[i];
      if (x === y || y === undefined) continue;
      return typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y));
    }
    return 0;
  };
  const list = [...rows].sort(compare);
  return down ? list.reverse() : list;
}
