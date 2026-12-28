/** What a statement rests on: the measured peak as a picture, the correlation, and the line the engine was given for it. */
import { type ReactNode, useEffect, useState } from "react";
import { request } from "../../core/client";
import { entityOf, peakOf, showPeak, useCrop } from "../../core/evidence";
import { useProject } from "../../core/project";
import { pick } from "../../core/selection";
import { goTo } from "../../core/stage";
import type { EngineRecord } from "../../generated/EngineRecord";
import type { Report } from "../../generated/Report";
import { type Key, ppm, said, tr, useT } from "../../i18n";
import { Button } from "../../parts";
import { Icon } from "../../parts/icons";
import { describeLink } from "../LinksTable";
import { correlationName } from "./words";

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
  return (
    <section className="evidence" aria-label={t("evidence.title")} aria-live="polite">
      <header>
        <h2>{shown.title}</h2>
        <Button look="quiet" small aria-label={t("close")} onPress={close}>
          <Icon name="close" />
        </Button>
      </header>
      <ul>
        {shown.refs.slice(0, MOST).map(id => (
          <li key={id}>
            <Card id={id} report={report} engine={engine} />
          </li>
        ))}
        {shown.refs.length > MOST ? (
          <li className="small soft evidence-more">{t("evidence.more", { n: shown.refs.length - MOST })}</li>
        ) : null}
      </ul>
    </section>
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
    const basis = said(correlation.basis);
    // The reason of a proposal often begins with the strength itself.
    const named = basis.includes(t("peak.snr", { n: "" }).trim());
    const strength = correlation.snr === null || named ? "" : `, ${t("peak.snr", { n: Math.round(correlation.snr) })}`;
    lines.push(`${describeLink(entity)}${strength}`, basis);
    if (correlation.bonds !== null) {
      const key = correlation.violated ? "evidence.tooFar" : "evidence.bonds";
      lines.push(<span className={correlation.violated ? "attention" : ""}>{t(key, { n: correlation.bonds })}</span>);
    }
  } else if (entity.type === "atom") {
    name = entity.shift === null ? entity.label : `${ppm(entity.shift)} ppm`;
    lines.push(said(entity.hydrogens.basis), said(entity.hybrid.basis));
  } else if (entity.type === "peak") {
    name = entity.at.map(v => ppm(v)).join(" / ");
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
            <pre className="selectable">{part.lines.map(l => l.text).join("\n")}</pre>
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
