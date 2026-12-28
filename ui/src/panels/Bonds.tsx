/** Bonds known in advance: two atoms are picked in the list and joined, or parted again. */
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { allOf, useAll, useIsPast, useProject } from "../core/project";
import { useSelection } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Bond } from "../generated/Bond";
import { ppm, tr, useT } from "../i18n";
import { Button } from "../parts";

export const nameOf = (atom: Atom) => (atom.shift === null ? atom.label : ppm(atom.shift));

/** The two atoms picked, if it is exactly two, with the bond between them. */
export function pickedPair(): { a: Atom; b: Atom; bond: Bond | null } | null {
  const { entities } = useProject.getState();
  const atoms = [...useSelection.getState().picked].map(id => entities.get(id));
  const [a, b] = atoms;
  if (atoms.length !== 2 || a?.type !== "atom" || b?.type !== "atom") return null;
  const joins = (x: Bond) => (x.a === a.id && x.b === b.id) || (x.a === b.id && x.b === a.id);
  return { a, b, bond: allOf(entities, "bond").find(joins) ?? null };
}

export function joinPicked(): Promise<unknown> | undefined {
  const pair = pickedPair();
  if (!pair) return undefined;
  return pair.bond
    ? attempt(run("bonds.remove", { bonds: [pair.bond.id] }))
    : attempt(run("bonds.add", { a: pair.a.id, b: pair.b.id }));
}

export const joinName = () => tr(pickedPair()?.bond ? "bond.remove" : "bond.add");

/** Partners in fixed bonds, for the row of an atom: `–O1`. */
export function useBonded(atom: string): string {
  const bonds = useAll("bond");
  const entities = useProject(s => s.entities);
  const others = bonds.filter(b => b.a === atom || b.b === atom).map(b => entities.get(b.a === atom ? b.b : b.a));
  return others.map(o => (o?.type === "atom" ? `–${o.label}` : "")).join(" ");
}

export function BondBar() {
  const t = useT();
  useSelection(s => s.picked);
  useAll("bond");
  const past = useIsPast();
  const pair = pickedPair();
  if (!pair || past) return null;
  return (
    <div className="bond-bar">
      <span>
        {nameOf(pair.a)} – {nameOf(pair.b)}
      </span>
      <Button small look={pair.bond ? "plain" : "primary"} onPress={() => void joinPicked()}>
        {t(pair.bond ? "bond.remove" : "bond.add")}
      </Button>
    </div>
  );
}
