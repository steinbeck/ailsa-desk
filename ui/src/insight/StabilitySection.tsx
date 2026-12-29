/** The result with none, one and two long-range couplings, one below the other. */

import { nameOf } from "../core/candidates";
import { hover, pick } from "../core/selection";
import { goTo } from "../core/stage";
import type { Stage } from "../generated/Stage";
import { count, ppm, said, useT } from "../i18n";
import { Structure } from "../molecule/Structure";
import { Button } from "../parts";
import { testIdea, useIdea } from "./idea";
import { findStability, stopJob, useStability, useStabilityJob } from "./stability";
import "./insight.css";

/** Searched, but not to the end: with more freedom a search only gets longer. */
const cutShort = (stage: Stage | null | undefined) => stage != null && stage.outcome !== null && !stage.complete;

export function StabilitySection() {
  const t = useT();
  const answer = useStability();
  const job = useStabilityJob();
  if (!answer || (answer.stages.length === 0 && !answer.refused)) return null;
  const { stages, refused, own } = answer;
  const missing = stages.some((s, i) => s.outcome === null && !cutShort(stages[i - 1]));
  const progress = job?.state.is === "running" ? job.state.text : null;
  return (
    <section aria-labelledby="stability" aria-busy={job !== null}>
      <h2 id="stability">{t("stability.title")}</h2>
      <p className="small soft">{refused ? said(refused) : t("stability.text")}</p>
      {stages.length > 0 ? (
        <table className="whatif stability">
          <thead>
            <tr>
              <th scope="col">{t("stability.allowed")}</th>
              <th scope="col">{t("stability.structures")}</th>
              <th scope="col">{t("stability.first")}</th>
            </tr>
          </thead>
          <tbody>
            {stages.map(stage => (
              <Row key={stage.allowed} stage={stage} before={stages[stage.allowed - 1] ?? null} />
            ))}
          </tbody>
        </table>
      ) : null}
      {own.length > 0 ? (
        <div className="small">
          <p>{t("stability.own")}</p>
          <ul className="stability-own">
            {own.map(link => (
              <li key={link.id}>
                <button type="button" className="plain-link" onClick={() => pick(link.id)}>
                  {said(link.text)}
                </button>{" "}
                <span className="soft">{t("stability.ownReach", { from: link.reach[0], to: link.reach[1] })}</span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      {job ? (
        <p className="stability-act">
          <span aria-live="polite">
            {t("stability.searching")}
            {progress ? ` ${said(progress)}` : ""}
          </span>
          <Button small onPress={() => void stopJob(job.job)}>
            {t("stability.stop")}
          </Button>
        </p>
      ) : missing && !refused ? (
        <p className="stability-act">
          <Button small onPress={() => void findStability()}>
            {t("stability.search")}
          </Button>
          <span className="small soft">{t("stability.kept")}</span>
        </p>
      ) : null}
    </section>
  );
}

function Row({ stage, before }: { stage: Stage; before: Stage | null }) {
  const t = useT();
  const { first, allowed } = stage;
  const names = [t("stability.none"), t("stability.one"), t("stability.two")];
  const number = stage.complete ? count(stage.structures) : t("doubts.atLeast", { n: stage.structures });
  const other = stage.stays === false && first !== null;
  // Drawn once is enough.
  const carbons = first?.atoms.filter(a => a.element === "C").length ?? 0;
  const known = other && before?.stays === false && before.first && nameOf(before.first) === nameOf(first);
  return (
    <tr>
      <th scope="row">{names[allowed]}</th>
      <td>
        {stage.outcome ? (
          number
        ) : (
          <span className="soft">{t(cutShort(before) ? "stability.pointless" : "stability.open")}</span>
        )}
      </td>
      <td className="stability-first">
        {stage.outcome && first ? (
          <p>
            {other ? (
              <strong className="attention">{t(known ? "stability.otherSame" : "stability.other")}</strong>
            ) : null}
            {stage.stays ? <strong>{t("stability.stays")}</strong> : null}{" "}
            {first.mean !== null ? t("stability.mean", { mean: ppm(first.mean, 1) }) : null}
            {first.mean !== null && first.compared < carbons ? (
              <span className="attention small"> {t("compared.some", { n: first.compared, m: carbons })}</span>
            ) : null}
          </p>
        ) : null}
        {other && !known ? <Other stage={stage} first={first} /> : null}
        {stage.stays && !stage.complete ? <p className="small soft">{t("stability.asFar")}</p> : null}
      </td>
    </tr>
  );
}

/** What comes first instead, what it takes for that, and where the present first one ends up. */
function Other({ stage, first }: { stage: Stage; first: NonNullable<Stage["first"]> }) {
  const t = useT();
  return (
    <div className="stability-other">
      <Structure candidate={first} label={first.smiles} maxScale={0.8} />
      <div>
        {stage.long.length > 0 ? (
          <>
            <p className="small">{t("stability.needs", { n: stage.long.length })}</p>
            <ul>
              {stage.long.map(link => (
                <li key={link.id}>
                  <button
                    type="button"
                    className="plain-link"
                    onClick={() => pick(link.id)}
                    onPointerEnter={() => hover(link.id)}
                    onPointerLeave={() => hover(null)}
                  >
                    {said(link.text)}
                  </button>
                </li>
              ))}
            </ul>
          </>
        ) : null}
        {stage.place !== null ? <p className="small soft">{t("stability.place", { n: stage.place })}</p> : null}
        <Button
          small
          onPress={() => {
            useIdea.setState({ text: first.smiles });
            void testIdea({ text: first.smiles });
            goTo("compare");
          }}
        >
          {t("stability.compare")}
        </Button>
      </div>
    </div>
  );
}
