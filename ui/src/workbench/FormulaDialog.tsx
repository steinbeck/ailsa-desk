/** Molecular formulas for an exact mass; the one chosen becomes the formula of the sample, together with the mass. */
import { useEffect, useMemo, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { create } from "zustand";
import { Refused, request, run } from "../core/client";
import { prettyFormula } from "../core/formula";
import { latest } from "../core/latest";
import { attempt } from "../core/notice";
import type { Formulas } from "../generated/Formulas";
import { count, said, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { readElements } from "./elements";

const useFormulaDialog = create<{ mz: number | null; isOpen: boolean }>(() => ({ mz: null, isOpen: false }));

export const askFormula = (mz: number | null): void => useFormulaDialog.setState({ mz, isOpen: true });
const close = () => useFormulaDialog.setState({ isOpen: false });

export function FormulaDialog() {
  const t = useT();
  const { mz, isOpen } = useFormulaDialog();
  return (
    <ModalOverlay className="veil" isOpen={isOpen} onOpenChange={open => !open && close()} isDismissable>
      <Modal className="popover formula-modal">
        <Dialog className="formula-dialog" aria-label={t("mass.title")}>
          <FormulaForm key={mz ?? 0} mz={mz} />
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

const read = (text: string) => Number(text.trim().replace(",", "."));

function FormulaForm({ mz }: { mz: number | null }) {
  const t = useT();
  const [mass, setMass] = useState(mz === null ? "" : mz.toFixed(4));
  const [ion, setIon] = useState("[M+H]+");
  const [ions, setIons] = useState<string[]>(["[M+H]+"]);
  const [tolerance, setTolerance] = useState("5");
  const [elements, setElements] = useState("C1- H N O S2 Cl3 Br2");
  const [found, setFound] = useState<Formulas | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);
  useEffect(() => {
    request<string[]>("formula.ions").then(setIons, () => {});
  }, []);
  const ask = useMemo(
    () =>
      latest(
        (question: object) => request<Formulas>("formula.suggest", question),
        list => {
          setFound(list);
          setFailure(null);
        },
        error => {
          setFound(null);
          setFailure(error instanceof Refused ? said(error.text) : String(error));
        },
      ),
    [],
  );
  const range = readElements(elements);
  useEffect(() => {
    const allowed = readElements(elements);
    const [value, ppm] = [read(mass), read(tolerance)];
    if (mass.trim() && Number.isFinite(value) && Number.isFinite(ppm) && ppm > 0 && allowed) {
      ask({ mz: value, ion, tolerance_ppm: ppm, elements: allowed });
    } else setFound(null);
  }, [mass, ion, tolerance, elements, ask]);
  const take = async () => {
    if (!chosen) return;
    const exact_mass = { mz: read(mass), ion, tolerance_ppm: read(tolerance) };
    if (await attempt(run("sample.set", { formula: chosen, exact_mass }))) close();
  };
  return (
    <form
      className="form"
      onSubmit={e => {
        e.preventDefault();
        void take();
      }}
    >
      <Heading slot="title" className="formula-title">
        {t("mass.title")}
      </Heading>
      <div className="formula-fields">
        <label>
          <span className="small soft">m/z</span>
          <input className="field" inputMode="decimal" value={mass} onChange={e => setMass(e.target.value)} />
        </label>
        <Choose
          label={t("mass.ion")}
          hideLabel
          value={ion}
          options={ions.map(i => ({ key: i, text: i }))}
          onChange={setIon}
        />
        <label>
          <span className="small soft">± ppm</span>
          <input
            className="field short"
            inputMode="decimal"
            value={tolerance}
            onChange={e => setTolerance(e.target.value)}
          />
        </label>
      </div>
      <label className="formula-elements">
        <span className="small soft">{t("mass.elements")}</span>
        <input
          className="field"
          value={elements}
          onChange={e => setElements(e.target.value)}
          spellCheck={false}
          aria-invalid={range === null}
        />
      </label>
      {failure ? <p className="attention">{failure}</p> : null}
      <div className="scroll formula-list" role="radiogroup" aria-label={t("mass.title")}>
        <div className="formula-head small soft" aria-hidden="true">
          <span>{t("sample.formula")}</span>
          <span>{t("mass.deviation")}</span>
          <span>{t("mass.unsaturation")}</span>
        </div>
        {found?.candidates.map(c => (
          <label key={c.formula} className="formula-row" data-lit={chosen === c.formula || undefined}>
            <input
              type="radio"
              name="formula"
              checked={chosen === c.formula}
              onChange={() => setChosen(c.formula)}
              className="visually-hidden"
            />
            <span className="signal-at">{prettyFormula(c.formula)}</span>
            <span>{`${c.deviation_ppm > 0 ? "+" : ""}${c.deviation_ppm.toFixed(2)} ppm`}</span>
            <span>{c.unsaturation}</span>
            <span className="small attention">{c.marks.map(said).join("; ")}</span>
          </label>
        ))}
      </div>
      <p className="small soft" aria-live="polite">
        {found
          ? [
              t("mass.found", { n: count(found.total) }),
              found.impossible > 0 ? t("mass.impossible", { n: found.impossible }) : "",
              found.complete ? "" : t("mass.incomplete"),
            ]
              .filter(Boolean)
              .join(" ")
          : t("mass.enter")}
      </p>
      <div className="form-end">
        <Button look="quiet" onPress={close}>
          {t("cancel")}
        </Button>
        <Button look="primary" type="submit" isDisabled={!chosen}>
          {t("mass.take")}
        </Button>
      </div>
    </form>
  );
}
