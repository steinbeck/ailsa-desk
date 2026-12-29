/**
 * What stands on a button beside the thing it is about: signals, correlations, atoms, candidates, steps. Here it can be found
 * by name as well; it then acts on what is chosen, or shows the place where the rest is entered.
 */
import { toggleSide } from "../around/layout";
import type { PeakRole } from "../generated/PeakRole";
import type { Verdict } from "../generated/Verdict";
import { said, tr } from "../i18n";
import { useAsking } from "../insight/compare";
import { show } from "../spectrum/views";
import { type Action, provideActions, provideSource } from "./actionList";
import { nameOf, useCandidates } from "./candidates";
import { request, run } from "./client";
import { allowReach, chosenLinks, usualReach } from "./links";
import { attempt } from "./notice";
import { allOf, useProject } from "./project";
import { takenBack } from "./record";
import { useSelection } from "./selection";
import { goTo } from "./stage";

const project = () => useProject.getState();
const present = () => project().status === "open" && project().past === null;

const pickedPeaks = () => allOf(project().entities, "peak").filter(p => useSelection.getState().picked.has(p.id));
const pickedRanges = () => allOf(project().entities, "range").filter(r => useSelection.getState().picked.has(r.id));
const pickedLinks = () => chosenLinks(useSelection.getState().picked, project().entities);
const pickedAtoms = () => allOf(project().entities, "atom").filter(a => useSelection.getState().picked.has(a.id));
const conclusion = () =>
  allOf(project().entities, "outcome")
    .filter(c => !c.withdrawn)
    .at(-1);

/** Presses a button of the left column, which opens the small window beside it. */
function press(selector: string): void {
  toggleSide("left", true);
  window.setTimeout(() => document.querySelector<HTMLElement>(`#side-left ${selector}`)?.click(), 60);
}

const role = (what: PeakRole, also: string[]): Action => ({
  id: `signals.role.${what}`,
  group: "spectra",
  name: () => tr("action.role", { what: tr(`role.${what}`) }),
  also: ["mark signals", "Signale markieren", "peak type", ...also],
  inMenu: false,
  can: () => present() && pickedPeaks().some(p => p.role !== what),
  act: () => attempt(run("peaks.set_role", { peaks: pickedPeaks().map(p => p.id), role: what })),
});

const propose = (kind: "cosy" | "hmbc", also: string[]): Action => {
  const spectrum = () => allOf(project().entities, "spectrum").find(s => s.kind === kind);
  return {
    id: `links.propose.${kind}`,
    group: "case",
    name: () => tr("guide.linksDo", { spectrum: spectrum()?.label ?? kind.toUpperCase() }),
    also: ["propose correlations", "Korrelationen vorschlagen", "cross-peaks", "Kreuzsignale", ...also],
    // Without protons on the atoms there is nothing a cross-peak could be assigned to.
    can: () =>
      present() && spectrum() !== undefined && allOf(project().entities, "atom").some(a => a.proton_shifts.length > 0),
    act: async () => {
      const id = spectrum()?.id;
      if (!id) return;
      goTo("spectra");
      show(id, false);
      await attempt(run("links.propose", { spectrum: id, tolerance_indirect: 0, tolerance_proton: 0 }));
    },
  };
};

const actions: Action[] = [
  role("impurity", ["impurity", "Verunreinigung", "grease", "Fett"]),
  role("solvent", ["solvent", "Lösungsmittel"]),
  role("signal", ["real signal", "echtes Signal"]),
  role("artefact", ["artefact", "artifact", "Artefakt", "t1 noise"]),
  role("unsure", ["doubtful", "unsicher", "zweifelhaft"]),
  {
    id: "signals.remove",
    group: "spectra",
    name: () => tr("action.removeSignals"),
    keys: "Delete Backspace",
    scope: "spectrum",
    also: ["delete peak", "Signal löschen", "delete integral", "Integral löschen", "Peak"],
    can: () => present() && pickedPeaks().length + pickedRanges().length > 0,
    act: async () => {
      const [peaks, ranges] = [pickedPeaks().map(p => p.id), pickedRanges().map(r => r.id)];
      if (peaks.length > 0) await attempt(run("peaks.remove", { peaks }));
      if (ranges.length > 0) await attempt(run("ranges.remove", { ranges }));
    },
  },
  propose("cosy", ["neighbours", "Nachbarn"]),
  propose("hmbc", ["long range", "Fernkopplung"]),
  {
    id: "link.reach",
    group: "case",
    name: () => {
      const links = pickedLinks();
      return tr(links.length > 0 && !links.every(usualReach) ? "links.reachUsual" : "links.reachFour");
    },
    also: ["four bonds", "vier Bindungen", "4J", "long-range coupling", "Fernkopplung", "reach", "Reichweite", "ELIM"],
    can: () => present() && allowReach(pickedLinks()) !== null,
    act: () => {
      const reach = allowReach(pickedLinks());
      if (reach) return attempt(run("links.set", { links: pickedLinks().map(l => l.id), status: "used", reach }));
    },
  },
  {
    id: "atom.add",
    group: "case",
    name: () => tr("action.addAtom"),
    also: ["add atom", "Atom hinzufügen", "nitrogen", "Stickstoff", "oxygen", "Sauerstoff", "element", "heteroatom"],
    can: present,
    act: () => press(".atom-add"),
  },
  {
    id: "atom.edit",
    group: "case",
    name: () => {
      const [atom] = pickedAtoms();
      return atom ? tr("atoms.edit", { label: atom.label }) : tr("action.editAtom");
    },
    also: ["hydrogens", "Wasserstoffe", "hybridisation", "Hybridisierung", "remove atom", "Atom entfernen", "charge"],
    can: () => present() && pickedAtoms().length === 1,
    act: () => press(`[data-atom="${pickedAtoms()[0]?.id}"] .atom-edit`),
  },
  {
    id: "solvent.enter",
    group: "case",
    name: () => tr("action.solvent"),
    also: ["set solvent", "Lösungsmittel angeben", "CDCl3", "DMSO", "CD3OD"],
    can: () => present() && allOf(project().entities, "spectrum").length > 0,
    act: () => press(".solvent"),
  },
  {
    id: "conclude.withdraw",
    group: "case",
    name: () => tr("action.withdrawConclusion"),
    also: ["withdraw conclusion", "Schluss zurückziehen"],
    inMenu: false,
    can: () => present() && conclusion() !== undefined,
    act: () => {
      const id = conclusion()?.id;
      if (id) return attempt(run("conclusion.withdraw", { conclusion: id }));
    },
  },
];

/** Stands in grey where there is nothing yet to do it with, so that whoever looks for it learns that it exists. */
const notYet = (id: string, group: Action["group"], name: () => string, also: string[]): Action => ({
  id,
  group,
  name,
  also,
  inMenu: false,
  can: () => false,
  act: () => {},
});

/** The candidates side by side, or the first two as the comparison shows them; a reason is asked for there. */
function judgements(): Action[] {
  const { list, chosen } = useCandidates.getState();
  const items = list?.items ?? [];
  const shown = chosen.length > 0 ? items.filter(c => chosen.includes(nameOf(c))) : items.slice(0, 2);
  const words: Record<Verdict, string[]> = {
    favoured: ["favour candidate", "Kandidat bevorzugen", "prefer"],
    rejected: ["reject candidate", "Kandidat verwerfen", "exclude", "ausschließen"],
  };
  if (shown.length === 0)
    return [
      notYet("candidate.favoured", "case", () => tr("action.favouredNone"), words.favoured),
      notYet("candidate.rejected", "case", () => tr("action.rejectedNone"), words.rejected),
    ];
  return shown.flatMap(c =>
    (["favoured", "rejected"] as const).map(verdict => ({
      id: `candidate.${verdict}.${c.rank}`,
      group: "case" as const,
      name: () => tr(`action.${verdict}`, { n: c.rank }),
      also: words[verdict],
      inMenu: false as const,
      can: present,
      act: () => {
        useAsking.setState({ candidate: nameOf(c), verdict });
        goTo("compare");
      },
    })),
  );
}

/** More than somebody reads through; what is older stands in the record. */
const STEPS = 15;

function withdrawals(): Action[] {
  const { steps } = project();
  const gone = takenBack(steps);
  const also = ["take back step", "Schritt zurücknehmen", "withdraw", "rückgängig", "undo one step"];
  const left = steps.filter(s => s.kind.kind === "do" && s.actor.who !== "app" && !gone.has(s.step));
  if (left.length === 0) return [notYet("record.withdraw", "edit", () => tr("action.withdrawNone"), also)];
  return left
    .slice(-STEPS)
    .reverse()
    .map(s => ({
      id: `record.withdraw.${s.step}`,
      group: "edit" as const,
      name: () => tr("action.withdraw", { what: said(s.text) }),
      only: ["take", "back", "withdraw", "undo", "step", "zurücknehmen", "rückgängig", "schritt"],
      also,
      inMenu: false as const,
      can: present,
      act: () => attempt(request("withdraw", { step: s.step })),
    }));
}

provideActions(actions);
provideSource(judgements);
provideSource(withdrawals);
