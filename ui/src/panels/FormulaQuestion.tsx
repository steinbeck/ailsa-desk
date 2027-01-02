/**
 * Where the molecular formula is from, and the one question about it: which is right, if files, or a file and the entry, disagree. It
 * stands in the line at the top, or in the window that starts an AI while that is open, and nowhere else.
 */
import type { ReactNode } from "react";
import { run } from "../core/client";
import { prettyIon } from "../core/formula";
import { declineOffers, takeOffer, useFormulaOffers, whereFrom } from "../core/formulaOffers";
import { attempt } from "../core/notice";
import { useIsPast, useSample } from "../core/project";
import { useT } from "../i18n";
import { Button } from "../parts";

/** Below the field: the file the formula was read from, and the way to do without it. */
export function FormulaFrom() {
  const t = useT();
  const past = useIsPast();
  const sample = useSample();
  if (!sample?.formula || !sample.formula_file) return null;
  return (
    <p className="small soft formula-from">
      <span>{t("offer.from", { file: sample.formula_file })}</span>
      {past ? null : (
        <Button
          small
          look="quiet"
          hint={t("offer.removeHint")}
          onPress={() => void attempt(run("sample.set", { formula: "", charge: 0 }))}
        >
          {t("offer.remove")}
        </Button>
      )}
    </p>
  );
}

/** `children`: what else can be done from here, such as stopping an AI that waits for the answer. */
export function FormulaQuestion({ className, children }: { className: string; children?: ReactNode }) {
  const t = useT();
  const sample = useSample();
  const { offers } = useFormulaOffers();
  const [first] = offers;
  if (!first) return null;
  const entered = sample?.formula ? prettyIon(sample.formula, sample.charge) : null;
  const named = (formula: string, where: string) => t("offer.at", { formula, where });
  const only = offers.length === 1 && !entered;
  const about = only
    ? t(first.files.every(f => f.structure) ? "offer.drawn" : "offer.stands", { file: whereFrom(first) })
    : [
        ...(entered
          ? [named(entered, sample?.formula_file ? t("offer.file", { file: sample.formula_file }) : t("offer.entered"))]
          : []),
        ...offers.map(o => named(prettyIon(o.formula, o.charge), whereFrom(o))),
      ].join("; ");
  return (
    <section className={className} aria-label={t("offer.title")} role="alert">
      <p>
        <strong>
          {only ? t("offer.isIt", { formula: prettyIon(first.formula, first.charge) }) : t("offer.which")}
        </strong>{" "}
        <span className="soft">{about}</span>
      </p>
      <span className="guide-actions">
        {entered ? (
          <Button small onPress={() => void declineOffers()}>
            {t("offer.keep", { formula: entered })}
          </Button>
        ) : null}
        {offers.map(o => (
          <Button
            key={`${o.source} ${o.offer}`}
            small
            look={only ? "primary" : "plain"}
            onPress={() => void takeOffer(o)}
          >
            {only ? t("offer.take") : t("offer.takeThis", { formula: prettyIon(o.formula, o.charge) })}
          </Button>
        ))}
        {entered ? null : (
          <Button small look="quiet" onPress={() => void declineOffers()}>
            {t(only ? "offer.no" : "offer.none")}
          </Button>
        )}
        {children}
      </span>
    </section>
  );
}
