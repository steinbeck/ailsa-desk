/** Below the field for the formula: what files beside the measured data say about it, and the answer to that. */
import { prettyIon } from "../core/formula";
import { declineOffers, takeOffer, useFormulaOffers, whereFrom } from "../core/formulaOffers";
import { useIsPast, useSample } from "../core/project";
import { useT } from "../i18n";
import { Button } from "../parts";

export function FormulaOffers() {
  const t = useT();
  const past = useIsPast();
  const sample = useSample();
  const { offers } = useFormulaOffers();
  const entered = sample?.formula ? prettyIon(sample.formula, sample.charge) : null;
  const from =
    entered && sample?.formula_file ? (
      <p className="small soft formula-from">{t("offer.from", { file: sample.formula_file })}</p>
    ) : null;
  if (past || offers.length === 0) return from;
  return (
    <>
      {from}
      <section className="formula-offer" aria-label={t("offer.title")}>
        {entered ? <p className="attention">{t("offer.other", { formula: entered })}</p> : null}
        {!entered && offers.length > 1 ? <p className="attention">{t("offer.several")}</p> : null}
        {offers.map(o => (
          <div key={`${o.source} ${o.offer}`} className="formula-offered">
            <p>
              <b>{prettyIon(o.formula, o.charge)}</b> <span className="small soft">{whereFrom(o)}</span>
            </p>
            <Button small look={offers.length === 1 ? "primary" : "plain"} onPress={() => void takeOffer(o)}>
              {offers.length === 1 ? t("offer.take") : t("offer.takeThis", { formula: prettyIon(o.formula, o.charge) })}
            </Button>
          </div>
        ))}
        <Button small look="quiet" onPress={() => void declineOffers()}>
          {entered ? t("offer.keep", { formula: entered }) : offers.length > 1 ? t("offer.none") : t("offer.no")}
        </Button>
      </section>
    </>
  );
}
