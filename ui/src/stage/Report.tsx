/**
 * The report: what is claimed, what it rests on, what speaks against it, and how it was found. Every statement leads to the
 * measurement behind it. The PDF is printed from the same data.
 */
import { type ReactNode, useEffect, useState } from "react";
import { useCandidates } from "../core/candidates";
import { Refused, request } from "../core/client";
import { hydrogensName, prettyIon } from "../core/formula";
import { useIsPast, useProject } from "../core/project";
import { hover, pickMany, useHoverLit, useLit } from "../core/selection";
import { openDialog } from "../core/stage";
import type { Check } from "../generated/Check";
import type { Claim } from "../generated/Claim";
import type { Correlation } from "../generated/Correlation";
import type { Position } from "../generated/Position";
import type { Report as ReportData } from "../generated/Report";
import type { ReviewVerdict } from "../generated/ReviewVerdict";
import { type Key, ppm, said, useT } from "../i18n";
import { CarbonsCompared } from "../insight/CarbonsCompared";
import { Structure } from "../molecule/Structure";
import { Button } from "../parts";
import { Evidence, type Shown } from "./report/Evidence";
import { SaveBar } from "./report/SaveBar";
import { chosenBy, correlationName, otherSide, protonSide, signed, whoIs } from "./report/words";
import "./report/report.css";

type Show = (title: string, refs: readonly string[]) => void;

/** The report of the case as it is now; the last one stays visible until the new one is there. */
function useReport(): { report: ReportData | null; failure: string | null; loading: boolean } {
  const entities = useProject(s => s.entities);
  const live = useProject(s => s.live);
  const list = useCandidates(s => s.list);
  const [state, setState] = useState<{ report: ReportData | null; failure: string | null }>({
    report: null,
    failure: null,
  });
  const [loading, setLoading] = useState(true);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the report is asked for again after each change
  useEffect(() => {
    let current = true;
    setLoading(true);
    const wait = setTimeout(() => {
      request<ReportData>("report")
        .then(
          report => current && setState({ report, failure: null }),
          error => {
            const failure = error instanceof Refused ? said(error.text) : String(error);
            if (current) setState(s => ({ ...s, failure }));
          },
        )
        .finally(() => current && setLoading(false));
    }, 150);
    return () => {
      current = false;
      clearTimeout(wait);
    };
  }, [entities, live, list]);
  return { ...state, loading };
}

export function Report() {
  const t = useT();
  const { report, failure, loading } = useReport();
  const [shown, setShown] = useState<Shown | null>(null);
  const show: Show = (title, refs) => {
    pickMany(refs);
    setShown({ title, refs });
  };
  if (!report) return <p className={`empty ${failure ? "attention" : "soft"}`}>{failure ?? t("report.loading")}</p>;
  return (
    <div className="report-view" aria-busy={loading}>
      <SaveBar />
      <div className="scroll">
        <article className="report">
          <Head report={report} />
          <Claims title={t("report.support")} claims={report.support} show={show} />
          <Claims title={t("report.open")} claims={report.open} show={show} />
          <Checks checks={report.checks} show={show} />
          <Reviews report={report} show={show} />
          <RivalPart report={report} show={show} />
          <Judgements report={report} />
          <Assignment report={report} show={show} />
          <Correlations report={report} show={show} />
          <Inputs report={report} show={show} />
          <Method report={report} show={show} />
        </article>
      </div>
      {shown ? (
        <Evidence shown={shown} report={report} close={() => setShown(null)} />
      ) : (
        <p className="evidence-hint small soft">{t("evidence.none")}</p>
      )}
    </div>
  );
}

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="report-part">
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function Head({ report }: { report: ReportData }) {
  const t = useT();
  const { structure, place, mass } = report;
  const facts: [string, ReactNode][] = [];
  if (report.formula) {
    const formula = prettyIon(report.formula, report.charge);
    const n = report.unsaturation;
    facts.push([t("report.formula"), n === null ? formula : t("report.formulaText", { formula, n })]);
  }
  if (mass?.calculated && mass.ppm !== null) {
    const values = {
      ion: mass.ion,
      measured: ppm(mass.measured, 4),
      calculated: ppm(mass.calculated, 4),
      ppm: signed(mass.ppm),
    };
    facts.push([t("report.mass"), t("report.massText", values)]);
  }
  if (structure?.mean != null && structure.largest !== null) {
    facts.push([
      t("report.deviation"),
      <>
        {t("report.deviationText", { mean: ppm(structure.mean, 1), largest: ppm(structure.largest, 1) })}
        {report.usual_mean === null ? null : (
          <span className={structure.mean > report.usual_mean ? "attention" : "soft"}>
            <br />
            {t("report.usual", { usual: ppm(report.usual_mean, 1) })}
          </span>
        )}
        <span className="report-compared">
          <CarbonsCompared candidate={structure} usual={report.usual_outside ?? 0} />
        </span>
      </>,
    ]);
  }
  if (place) {
    const [rank, n] = place;
    facts.push([
      t("report.place"),
      n === 1 ? t("report.placeOnly") : rank > 0 ? t("report.placeText", { rank, n }) : n,
    ]);
    const search = report.complete ? "report.complete" : "report.incomplete";
    facts.push([
      t("report.search"),
      <span key="search" className={report.complete === false ? "attention" : ""}>
        {t(search)}
        {report.along ? ` (${t("report.along")})` : ""}
      </span>,
    ]);
  }
  const by = report.concluded_by;
  const who = by?.from === "human" ? t("report.drewPerson") : by ? whoIs(by) : "";
  // Why no structure is shown, if a search or a conclusion makes one expect it.
  const missing: Key | null = structure
    ? null
    : report.no_search
      ? "report.noSearch"
      : report.conclusion === null || report.complete === null
        ? null
        : report.complete
          ? "report.foundNone"
          : "report.foundNoneYet";
  const outdated = report.outdated ? <p className="attention">{t("report.outdated")}</p> : null;
  return (
    <header className="report-head">
      {report.title ? <p className="soft">{report.title}</p> : null}
      <h1>
        {report.verdict === "refuted"
          ? t("report.refuted", { what: t(`report.${report.headline}` as Key) })
          : t(`report.${report.headline}` as Key)}
      </h1>
      {who ? <p className="soft">{t("report.drew", { who })}</p> : null}
      {report.conclusion ? <Checked verdict={report.verdict} /> : null}
      {report.headline === "from_file" ? (
        <p>
          {t("report.fromFileText")}
          {place ? ` ${t("report.fromFileFound", { place: place[0], n: place[1] })}` : ""}
        </p>
      ) : null}
      {missing ? <p>{t(missing)}</p> : null}
      {report.headline === "not_concluded" && !missing ? (
        <p>{structure ? t("report.notConcludedText", { n: place?.[1] ?? 1 }) : t("report.nothing")}</p>
      ) : null}
      {report.changed_since === null ? null : <p className="attention">{t("report.changedSince")}</p>}
      {outdated}
      <div className="report-result">
        {structure ? (
          <figure>
            <Structure candidate={structure} label={structure.smiles} deviations maxScale={1.7} />
          </figure>
        ) : null}
        <dl>
          {facts.map(([name, value]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{value}</dd>
            </div>
          ))}
          {structure ? (
            <div>
              <dt>{t("report.smiles")}</dt>
              <dd className="selectable report-key">
                {structure.smiles}
                <br />
                <span className="small soft">{structure.key}</span>
              </dd>
            </div>
          ) : null}
        </dl>
      </div>
    </header>
  );
}

function ClaimLine({ claim, show }: { claim: Claim; show: Show }) {
  const text = said(claim.text);
  return (
    <li>
      {claim.refs.length === 0 ? (
        <span>{text}</span>
      ) : (
        <button type="button" className="claim" onClick={() => show(text, claim.refs)}>
          {text}
        </button>
      )}
    </li>
  );
}

function Claims({ title, claims, show }: { title: string; claims: readonly Claim[]; show: Show }) {
  if (claims.length === 0) return null;
  return (
    <Part title={title}>
      <ul className="claims">
        {claims.map((claim, i) => (
          <ClaimLine key={i} claim={claim} show={show} />
        ))}
      </ul>
    </Part>
  );
}

/** What the app itself has to say about the result, with the next step that would help. */
function Checks({ checks, show }: { checks: readonly Check[]; show: Show }) {
  const t = useT();
  if (checks.length === 0) return null;
  return (
    <Part title={t("report.checks")}>
      <ul className="claims">
        {checks.map((check, i) => {
          // The formula is no measurement that could be shown.
          const refs = check.refs.filter(id => id !== "sample");
          const text = said(check.text);
          return (
            <li key={i}>
              <div>
                {check.weight === "objection" ? <strong>{t("doubts.objection")}: </strong> : null}
                {refs.length > 0 ? (
                  <button type="button" className="claim" onClick={() => show(text, refs)}>
                    {text}
                  </button>
                ) : (
                  text
                )}
                {check.next ? <p className="small soft">{said(check.next)}</p> : null}
              </div>
            </li>
          );
        })}
      </ul>
      <p className="small soft report-note">{t("doubts.notAConfirmation")}</p>
    </Part>
  );
}

/** Whether a second AI has checked the conclusion, with the way to have it done. */
function Checked({ verdict }: { verdict: ReviewVerdict | null }) {
  const t = useT();
  const past = useIsPast();
  return (
    <p className={verdict === "objections" || verdict === "refuted" ? "attention" : "soft"}>
      {t(`report.checked.${verdict ?? "none"}`)}{" "}
      {verdict === null && !past ? (
        <Button look="quiet" small onPress={() => openDialog("ai", "review")}>
          {t("ai.review")}
        </Button>
      ) : null}
    </p>
  );
}

function Reviews({ report, show }: { report: ReportData; show: Show }) {
  const t = useT();
  if (report.reviews.length === 0) return null;
  return (
    <Part title={t("report.review")}>
      {report.reviews.map(review => (
        <div key={review.id}>
          <p>
            {t(`report.review.${review.verdict}` as Key)} <span className="soft">{whoIs(review.by)}</span>
          </p>
          <ul className="claims">
            {review.findings.map((claim, i) => (
              <ClaimLine key={i} claim={claim} show={show} />
            ))}
          </ul>
        </div>
      ))}
    </Part>
  );
}

/** What people and the AI thought of single candidates, with the reason each of them gave. */
function Judgements({ report }: { report: ReportData }) {
  const t = useT();
  if (report.judgements.length === 0) return null;
  return (
    <Part title={t("judge.title")}>
      <ul className="claims report-judgements">
        {report.judgements.map(j => (
          <li key={j.id} className="judged" data-verdict={j.verdict}>
            <div>
              <strong>{t(j.verdict === "favoured" ? "judge.favoured" : "judge.rejected")}</strong> {j.reason}{" "}
              <span className="soft">({j.by.from === "human" ? t("report.person") : whoIs(j.by)})</span>
              <p className="small soft selectable">{j.smiles}</p>
            </div>
          </li>
        ))}
      </ul>
    </Part>
  );
}

function RivalPart({ report, show }: { report: ReportData; show: Show }) {
  const t = useT();
  const { rival } = report;
  if (!rival) return null;
  const { candidate, separated_by, shift } = rival;
  return (
    <Part title={t("report.rival")}>
      <div className="report-rival">
        <figure>
          <Structure candidate={candidate} label={candidate.smiles} deviations maxScale={1.2} />
          {candidate.mean !== null ? (
            <figcaption className="small">{t("report.rivalMean", { mean: ppm(candidate.mean, 1) })}</figcaption>
          ) : null}
        </figure>
        <ul className="claims">
          {candidate.tied ? (
            <li className="attention">
              <span>{t("report.rivalTied")}</span>
            </li>
          ) : null}
          {shift ? (
            <li>
              <button type="button" className="claim" onClick={() => show(`${ppm(shift.observed)} ppm`, [shift.atom])}>
                {t("report.separatesShift", {
                  at: ppm(shift.observed),
                  here: signed(shift.here),
                  there: signed(shift.there),
                })}
              </button>
            </li>
          ) : null}
          {separated_by.map(s => (
            <li key={s.link}>
              <button type="button" className="claim" onClick={() => show(s.name, [s.link])}>
                {t("report.separates", {
                  name: s.name,
                  status: t(`links.${s.status}` as Key),
                  here: s.here,
                  there: s.there,
                })}
              </button>
            </li>
          ))}
          {separated_by.length === 0 ? (
            <li>
              <span>{t("report.separatesNothing")}</span>
            </li>
          ) : null}
        </ul>
      </div>
    </Part>
  );
}

/** A row that lights up with everything else and opens the evidence for it. */
function Row({ ids, onOpen, children }: { ids: readonly string[]; onOpen: () => void; children: ReactNode }) {
  const lit = useLit();
  const near = useHoverLit();
  return (
    <tr
      data-lit={ids.some(id => lit.has(id)) || undefined}
      data-near={ids.some(id => near.has(id)) || undefined}
      onPointerEnter={() => hover(ids[0] ?? null)}
      onPointerLeave={() => hover(null)}
      onClick={onOpen}
    >
      {children}
    </tr>
  );
}

function protonText(position: Position, overlapped: string): string {
  return position.protons
    .map(p => {
      if (p.overlapped) return `${ppm(p.listed)}, ${overlapped}`;
      const j = p.couplings.map(c => ppm(c, 1)).join(", ");
      return `${ppm(p.listed)}${p.pattern ? `, ${p.pattern}` : ""}${j ? ` (${j})` : ""}`;
    })
    .join("; ");
}

function Assignment({ report, show }: { report: ReportData; show: Show }) {
  const t = useT();
  const rows = report.positions.filter(p => p.shift !== null || p.protons.length > 0);
  if (rows.length === 0) return null;
  return (
    <Part title={t("report.assignment")}>
      <table className="report-table">
        <thead>
          <tr>
            <th scope="col">{t("report.position")}</th>
            <th scope="col" className="figure">
              ¹³C
            </th>
            <th scope="col">{t("report.type")}</th>
            <th scope="col">{t("report.protons")}</th>
            <th scope="col">{t("report.hmbcTo")}</th>
            <th scope="col" className="figure">
              {t("report.predicted")}
            </th>
            <th scope="col" className="figure">
              {t("report.deviationShort")}
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map(p => {
            const open = () => show(`${t("report.position")} ${p.name}`, p.atoms);
            const unsure = p.hmbc_unsure.length > 0 ? ` (${p.hmbc_unsure.join(", ")})` : "";
            return (
              <Row key={p.name} ids={p.atoms} onOpen={open}>
                <th scope="row">
                  <button type="button" onClick={open}>
                    {p.name}
                  </button>
                </th>
                <td className="figure">{p.shift === null ? "" : ppm(p.shift)}</td>
                <td>
                  {hydrogensName(p.element, p.hydrogens)} <span className="soft">{p.hybrid}</span>
                </td>
                <td>{protonText(p, t("report.overlapped"))}</td>
                <td>{p.hmbc.join(", ") + unsure}</td>
                <td className="figure">{p.predicted === null ? "" : ppm(p.predicted)}</td>
                <td className={`figure ${p.outside ? "attention" : ""}`}>
                  {p.deviation === null ? "" : signed(p.deviation)}
                </td>
              </Row>
            );
          })}
        </tbody>
      </table>
      <p className="small soft report-note">{t("report.shiftsFrom")}</p>
    </Part>
  );
}

function Correlations({ report, show }: { report: ReportData; show: Show }) {
  const t = useT();
  const all = report.correlations.filter(c => c.kind !== "one_bond");
  if (all.length === 0) return null;
  const quiet = (c: Correlation) => c.status === "used" && !c.long;
  const doubtful = all.filter(c => !quiet(c));
  const fine = all.filter(quiet);
  return (
    <Part title={t("report.correlations")}>
      <p className="small soft">{t("report.statusOfApp")}</p>
      {doubtful.length > 0 ? (
        <details open>
          <summary>{t("report.correlationsNotUsed", { n: doubtful.length })}</summary>
          <CorrelationTable rows={doubtful} show={show} />
        </details>
      ) : null}
      <details>
        <summary>{t("report.correlationsUsed", { n: fine.length })}</summary>
        <CorrelationTable rows={fine} show={show} />
      </details>
    </Part>
  );
}

function CorrelationTable({ rows, show }: { rows: readonly Correlation[]; show: Show }) {
  const t = useT();
  return (
    <table className="report-table">
      <thead>
        <tr>
          <th scope="col"> </th>
          <th scope="col">¹H</th>
          <th scope="col">{t("report.carbon")}</th>
          <th scope="col" className="figure">
            {t("report.noise")}
          </th>
          <th scope="col">{t("report.status")}</th>
          <th scope="col" className="figure">
            {t("report.bonds")}
          </th>
          <th scope="col">{t("report.why")}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(c => {
          const open = () => show(`${t(`kind.${c.kind}` as Key)} ${correlationName(c)}`, [c.id]);
          return (
            <Row key={c.id} ids={[c.id]} onOpen={open}>
              <th scope="row">
                <button type="button" onClick={open}>
                  {t(`kind.${c.kind}` as Key)}
                </button>
              </th>
              <td>{protonSide(c)}</td>
              <td>{otherSide(c)}</td>
              <td className="figure">{c.snr === null ? "" : Math.round(c.snr)}</td>
              <td>
                <span className={`line-${c.status}`}>{t(`links.${c.status}` as Key)}</span>
                <span className="small soft report-chosen">{chosenBy(c)}</span>
              </td>
              <td className={`figure ${c.long ? "attention" : ""}`}>
                {c.bonds === null ? "" : `${c.bonds}${c.long ? "*" : ""}`}
              </td>
              <td className="small">{said(c.basis)}</td>
            </Row>
          );
        })}
      </tbody>
    </table>
  );
}

/** What the search was given: chosen by the app, or decided by somebody. */
function Inputs({ report, show }: { report: ReportData; show: Show }) {
  const t = useT();
  return (
    <Part title={t(report.searched ? "report.inputs" : "report.inputsSoFar")}>
      <ul className="claims">
        {report.given.map((claim, i) => (
          <ClaimLine key={i} claim={claim} show={show} />
        ))}
      </ul>
      <p className="report-decided">{t(report.assumptions.length > 0 ? "report.decided" : "report.decidedNone")}</p>
      <ul className="claims">
        {report.assumptions.map((a, i) => (
          <li key={i}>
            <div>
              <button type="button" className="claim" onClick={() => show(said(a.text), [a.id])}>
                {said(a.text)}
              </button>
              <p className="small soft">
                {t("report.decidedBy", { who: whoIs(a.by), why: said(a.basis) || t("report.noReason") })}
              </p>
            </div>
          </li>
        ))}
      </ul>
    </Part>
  );
}

function Method({ report, show }: { report: ReportData; show: Show }) {
  const t = useT();
  return (
    <Part title={t("report.method")}>
      <ul className="claims">
        {report.searches.map(s => {
          const outcome = t(`report.outcome.${s.outcome}` as Key, { n: s.structures });
          const text = t("report.searchText", { engine: s.engine, outcome });
          return (
            <li key={s.id}>
              <div>
                <button type="button" className="claim" onClick={() => show(text, [s.id])}>
                  {text}
                </button>
                {s.basis ? <p className="small soft">{t("report.basis")}</p> : null}
              </div>
            </li>
          );
        })}
        {report.shares.map((share, i) => (
          <li key={i}>
            <span>
              {t("report.steps", {
                n: share.steps,
                who: share.who.who === "ai" ? share.who.model : t("report.human"),
              })}
            </span>
          </li>
        ))}
        {report.known_compounds ? (
          <li>
            <span>{said(report.known_compounds.text)}</span>
          </li>
        ) : null}
        {report.ai.length === 0 && report.shares.every(s => s.who.who !== "ai") ? (
          <li>
            <span>{t("report.noAi")}</span>
          </li>
        ) : null}
      </ul>
      <p className="small soft">
        {t("report.programs")}: {report.programs.map(p => `${p.name} ${p.version} (${said(p.what_for)})`).join("; ")}
      </p>
    </Part>
  );
}
