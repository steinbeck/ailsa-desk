/** Molecular formulas that files state and that are in dispute: the core takes the one all files agree on by itself. */
import { useEffect } from "react";
import { create } from "zustand";
import type { FormulaOffer } from "../generated/FormulaOffer";
import { tr } from "../i18n";
import { request, run } from "./client";
import { attempt } from "./notice";
import { useProject } from "./project";

export const useFormulaOffers = create<{ offers: readonly FormulaOffer[] }>(() => ({ offers: [] }));

let round = 0;

/** Asks again after every step: a formula typed by hand can be the one of the file, or another one. Used once, in the frame. */
export function useFollowFormulaOffers(): void {
  const opened = useProject(s => s.opened);
  const step = useProject(s => s.steps.length);
  const past = useProject(s => s.past !== null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `opened` and `step` stand for what the answer rests on
  useEffect(() => {
    const mine = ++round;
    if (past) {
      useFormulaOffers.setState({ offers: [] });
      return;
    }
    request<FormulaOffer[]>("formula.offers").then(
      offers => mine === round && useFormulaOffers.setState({ offers }),
      () => mine === round && useFormulaOffers.setState({ offers: [] }),
    );
  }, [opened, step, past]);
}

export const takeOffer = ({ source, offer }: FormulaOffer): Promise<unknown> =>
  attempt(run("sample.formula_from_file", { source, offer }));

export const declineOffers = (): Promise<unknown> => attempt(run("sample.decline_formulas", {}));

/** Where a formula stands: the files by name, and how it was got from them. `folder` where several were opened: files in them may have the
    same name. */
export function whereFrom({ files }: FormulaOffer, folder?: string): string {
  const shown = files.slice(0, 3).map(f => {
    const name = tr("offer.file", { file: f.path });
    const drawn = f.structure ? tr("offer.structure", { file: name }) : name;
    return f.beside ? tr("offer.beside", { file: drawn }) : drawn;
  });
  if (files.length > shown.length) shown.push(tr("offer.more", { n: files.length - shown.length }));
  const all = shown.join(", ");
  return folder ? tr("offer.of", { file: all, folder }) : all;
}
