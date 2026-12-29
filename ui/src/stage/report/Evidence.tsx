/** What a statement rests on: the measured peak as a picture, the correlation, and the line the engine was given for it. */
import { type ReactNode, useEffect, useState } from "react";
import { request } from "../../core/client";
import { entityOf, peakOf, showPeak, useCrop } from "../../core/evidence";
import { useProject } from "../../core/project";
import { pick } from "../../core/selection";
import { goTo } from "../../core/stage";
import type { Candidate } from "../../generated/Candidate";
import type { CandidateAtom } from "../../generated/CandidateAtom";
import type { EngineRecord } from "../../generated/EngineRecord";
import type { Report } from "../../generated/Report";
import { type Key, ppm, said, tr, useT } from "../../i18n";
import { Button } from "../../parts";
import { Icon } from "../../parts/icons";
import { describeLink } from "../LinkBar";
import { chosenBy, correlationName, signed } from "./words";

/** Cards at once: each has a picture of its own, and nobody compares forty of them. */
const MOST = 8;

export interface Shown {
  title: string;
  refs: readonly string[];
}

/** Input and answer of a search; without one the input the present entries give. */
function useEngine(run: string | null): EngineRecord | null {
  const [record, setRecord] = useState<EngineRecord | null>(null);
  useEffect(() => {
    setRecord(null);
    let current = true;
    request<EngineRecord>("engine.record", { run }).then(
      r => current && setRecord(r),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [run]);
  return record;
}

export function Evidence({ shown, report, close }: { shown: Shown; report: Report; close: () => void }) {
  const t = useT();
  const engine = useEngine(report.searches.find(s => s.basis)?.id ?? null);
  const [all, setAll] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another statement starts folded again
  useEffect(() => setAll(false), [shown]);
  // A statement about shifts rests on all carbons at once: they are one table, not a card each.
  const compared = shown.refs.filter(id => report.structure?.atoms.some(a => a.id === id && a.predicted !== null));
  // Such a statement names the search it was compared in. One about bonds or couplings names atoms only: each has its card, with
  // the lines the engine was given.
  const ofSearch = shown.refs.some(id => report.searches.some(s => s.id === id));
  const shifts = ofSearch && compared.length > 1 ? compared : [];
  const cards = shown.refs.filter(id => !shifts.includes(id));
  return (
    <section className="evidence" aria-label={t("evidence.title")} aria-live="polite">
      <header>
        <h2>{shown.title}</h2>
        <Button look="quiet" small aria-label={t("close")} onPress={close}>
          <Icon name="close" />
        </Button>
      </header>
      <ul>
        {shifts.length > 0 ? (
          <li>
            <ShiftCard ids={shifts} report={report} />
          </li>
        ) : null}
        {cards.slice(0, all ? undefined : MOST).map(id => (
          <li key={id}>
            <Card id={id} report={report} engine={engine} />
          </li>
        ))}
        {!all && cards.length > MOST ? (
          <li className="evidence-more">
            <Button small onPress={() => setAll(true)}>
              {t("evidence.all", { n: cards.length - MOST })}
            </Button>
          </li>
        ) : null}
      </ul>
    </section>
  );
}

/** Measured and predicted shift of each carbon, here and in the rival; a row leads to its signal. */
function ShiftCard({ ids, report }: { ids: readonly string[]; report: Report }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const at = (c: Candidate | undefined | null, id: string) => c?.atoms.find(a => a.id === id) ?? null;
  const rival = report.rival?.candidate;
  const difference = (a: CandidateAtom | null) =>
    a?.predicted != null ? `${ppm(a.predicted, 1)} (${a.deviation === null ? "–" : signed(a.deviation)})` : "–";
  return (
    <article className="evidence-card evidence-shifts">
      <table>
        <caption className="small soft">{t("evidence.shifts")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("evidence.measured")}</th>
            <th scope="col">{t("evidence.here")}</th>
            {rival ? <th scope="col">{t("evidence.there")}</th> : null}
          </tr>
        </thead>
        <tbody>
          {ids.map(id => {
            const here = at(report.structure, id);
            const peak = peakOf(entities, id);
            const measured = here?.observed == null ? "–" : ppm(here.observed);
            return (
              <tr key={id}>
                <th scope="row">
                  {peak ? (
                    <button
                      type="button"
                      className="claim"
                      onClick={() => {
                        showPeak(peak);
                        goTo("spectra");
                      }}
                    >
                      {measured}
                    </button>
                  ) : (
                    measured
                  )}
                </th>
                <td className={here?.outside ? "attention" : ""}>{difference(here)}</td>
                {rival ? (
                  <td className={at(rival, id)?.outside ? "attention" : ""}>{difference(at(rival, id))}</td>
                ) : null}
              </tr>
            );
          })}
        </tbody>
      </table>
    </article>
  );
}

function Card({ id, report, engine }: { id: string; report: Report; engine: EngineRecord | null }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const entity = entities.get(id);
  const peak = peakOf(entities, id);
  const spectrum = entityOf(entities, peak?.spectrum ?? null, "spectrum");
  const crop = useCrop(peak, 300, 200);
  const correlation = report.correlations.find(c => c.id === id);
  const search = report.searches.find(s => s.id === id);
  if (!entity) return null;
  if (search) return <SearchCard report={report} id={id} />;
  const lines: ReactNode[] = [];
  let name = id;
  // HSQC lines are written for the atom, all others for the correlation itself.
  const about = correlation?.kind === "one_bond" ? (correlation.b[0]?.atom ?? id) : id;
  const written = engine?.parts[0]?.lines.filter(l => l.about === about).map(l => l.text) ?? [];
  if (entity.type === "link" && correlation) {
    name = `${t(`kind.${entity.kind}` as Key)} ${correlationName(correlation)}`;
    const strength = correlation.snr === null ? "" : `, ${t("peak.snr", { n: Math.round(correlation.snr) })}`;
    lines.push(`${describeLink(entity)}${strength}`, chosenBy(correlation), said(correlation.basis));
    if (correlation.bonds !== null) {
      const key = correlation.violated ? "evidence.tooFar" : "evidence.bonds";
      lines.push(<span className={correlation.violated ? "attention" : ""}>{t(key, { n: correlation.bonds })}</span>);
    }
  } else if (entity.type === "atom") {
    name = entity.shift === null ? entity.label : `${ppm(entity.shift)} ppm`;
    lines.push(said(entity.hydrogens.basis), said(entity.hybrid.basis));
  } else if (entity.type === "peak") {
    // The proton first, as in the names of correlations.
    name = [...entity.at]
      .reverse()
      .map(v => ppm(v))
      .join(" / ");
    if (entity.snr !== null) lines.push(t("peak.snr", { n: Math.round(entity.snr) }));
  } else if ("basis" in entity && typeof entity.basis === "object") {
    name = report.assumptions.filter(a => a.id === id).map(a => said(a.text))[0] ?? id;
    lines.push(said(entity.basis));
  }
  return (
    <article className="evidence-card">
      {crop && spectrum ? <img src={crop} alt={t("evidence.crop", { spectrum: spectrum.label })} /> : null}
      <div>
        <h3>{name}</h3>
        {lines
          .filter(l => l !== "")
          .map((line, i) => (
            <p key={i} className="small">
              {line}
            </p>
          ))}
        {engine ? (
          written.length > 0 ? (
            <p className="small">
              {t("evidence.engine")}: <code className="selectable">{written.join(" · ")}</code>
            </p>
          ) : (
            <p className="small soft">{t("evidence.notInEngine")}</p>
          )
        ) : null}
        <p className="evidence-ways">
          {peak && spectrum ? (
            <Button
              small
              onPress={() => {
                showPeak(peak);
                goTo("spectra");
              }}
            >
              {t("evidence.inSpectrum", { spectrum: spectrum.label })}
            </Button>
          ) : null}
          {entity.type === "link" ? (
            <Button
              small
              onPress={() => {
                pick(id);
                goTo("links");
              }}
            >
              {t("evidence.inTable")}
            </Button>
          ) : null}
        </p>
      </div>
    </article>
  );
}

/** The whole conversation with the engine: what it was given, how it ended, and its solution as it numbers the atoms. */
function SearchCard({ report, id }: { report: Report; id: string }) {
  const t = useT();
  const engine = useEngine(id);
  const search = report.searches.find(s => s.id === id);
  if (!engine || !search) return null;
  const sign = ["", "–", "=", "≡"];
  const bonds = search.basis
    ? (report.structure?.bonds.map(b => `${b.a + 1}${sign[b.order] ?? "–"}${b.b + 1}`).join("  ") ?? "")
    : "";
  return (
    <article className="evidence-card evidence-search">
      <div>
        <h3>{search.engine}</h3>
        {engine.parts.map((part, i) => (
          <details key={i} open={i === 0}>
            <summary>
              {part.choices.length > 0 ? `${part.choices.join(", ")}: ` : ""}
              {part.solutions === null || part.seconds === null
                ? ""
                : tr("evidence.answer", { n: part.solutions, s: part.seconds.toFixed(2) })}
              {part.message ? ` (${part.message})` : ""}
            </summary>
            {/* biome-ignore lint/a11y/noNoninteractiveTabindex: a long input has to be scrolled with the keyboard as well */}
            <pre className="selectable" tabIndex={0}>
              {part.lines.map(l => l.text).join("\n")}
            </pre>
          </details>
        ))}
        {bonds ? (
          <p className="small">
            {t("evidence.solution")}: <code className="selectable">{bonds}</code>
          </p>
        ) : null}
      </div>
    </article>
  );
}
