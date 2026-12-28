/** What is left: the number of structures after every step, always with its unit and never looking more certain than it is. */
import { ToggleButton } from "react-aria-components";
import { act } from "../core/actionList";
import { choose, useCandidates } from "../core/candidates";
import { useChecks } from "../core/checks";
import { useAll, useProject } from "../core/project";
import { goTo, openDialog } from "../core/stage";
import type { Atom } from "../generated/Atom";
import type { Candidate } from "../generated/Candidate";
import type { LiveState } from "../generated/LiveState";
import { type Key, ppm, said, useT } from "../i18n";
import { Structure } from "../molecule/Structure";
import { Button, Section } from "../parts";
import { ConclusionNow } from "./Conclude";

type Tone = "plain" | "attention" | "alarm";

function headline(state: LiveState | null): { key: Key; values?: Record<string, number>; tone: Tone; more?: Key } {
  if (!state || state.is === "idle") return { key: "remains.idle", tone: "plain" };
  if (state.is === "off") return { key: "remains.off", tone: "plain", more: "remains.offText" };
  if (state.is === "searching") return { key: "remains.searching", tone: "plain" };
  const n = state.structures;
  const s = Math.round(state.seconds);
  switch (state.outcome) {
    case "solutions":
      return n === 1
        ? { key: "remains.structures", values: { n }, tone: "plain", more: "remains.single" }
        : { key: "remains.structures", values: { n }, tone: "plain" };
    case "no_solution":
      return { key: "remains.none", tone: "alarm", more: "remains.noneText" };
    case "time_limit":
      return n > 0
        ? { key: "remains.time", values: { n, s }, tone: "attention" }
        : { key: "remains.timeNone", values: { s }, tone: "attention" };
    // Incomplete stays incomplete, whatever number is left after the check.
    case "solution_limit":
      return n > 0
        ? { key: "remains.limit", values: { n }, tone: "attention", more: "remains.incomplete" }
        : { key: "remains.limitNone", tone: "attention", more: "remains.incomplete" };
    case "combination_limit":
      return { key: "remains.combinations", values: { n }, tone: "attention", more: "remains.incomplete" };
    case "refused":
      return { key: "remains.refused", tone: "alarm" };
    case "not_run":
      return { key: "remains.notRun", tone: "alarm" };
    case "cancelled":
      return { key: "remains.searching", tone: "plain" };
    case "failed":
      return { key: "remains.failed", tone: "alarm" };
  }
}

/** Only what was written down: the number after each step is worked out for the present alone. */
function RemainedThen() {
  const t = useT();
  const run = useAll("run").findLast(r => r.outcome !== "not_run" && r.outcome !== "failed");
  const whole = run?.outcome === "solutions" || run?.outcome === "no_solution";
  return (
    <Section title={t("remains.title")} grow={3}>
      <div className="remains">
        <p className="remains-number soft">{t("past.remains")}</p>
        {run ? (
          <p className="small">
            {t(whole ? "past.lastSearch" : "past.lastSearchOpen", { step: run.of_step, n: run.structures })}
          </p>
        ) : null}
      </div>
      <ConclusionNow />
    </Section>
  );
}

export function RemainsPanel() {
  const past = useProject(s => s.past !== null);
  return past ? <RemainedThen /> : <RemainNow />;
}

function RemainNow() {
  const t = useT();
  const state = useProject(s => s.live?.state ?? null);
  const { key, values, tone, more } = headline(state);
  return (
    <Section
      title={t("remains.title")}
      grow={3}
      end={
        state?.is === "done" ? (
          <Button look="quiet" small onPress={() => openDialog("conclude")}>
            {t("conclude.open")}
          </Button>
        ) : undefined
      }
    >
      <div className="remains" aria-live="polite">
        <p className={`remains-number ${tone === "plain" ? "" : tone}`}>{t(key, values)}</p>
        {state?.is === "done" && state.outcome === "solutions" && state.assignments > state.structures ? (
          <p className="small soft">{t("remains.assignments", { n: state.assignments })}</p>
        ) : null}
        {more ? <p className="small">{t(more)}</p> : null}
        {state?.is === "off" ? (
          <p>
            <Button small onPress={() => act("search.now")}>
              {t("action.searchNow")}
            </Button>
          </p>
        ) : null}
        {state?.is === "done" && state.message ? <p className="small soft selectable">{state.message}</p> : null}
      </div>
      <ConclusionNow />
      <Objections />
      <Candidates />
    </Section>
  );
}

/** The gravest things in full, the rest as a number: whoever sees the result has to see these. */
function Objections() {
  const t = useT();
  const list = useChecks(s => s.list);
  // What the headline already says is not said twice.
  const grave = list.filter(c => c.weight === "objection" && c.kind !== "incomplete" && c.kind !== "nothing_fits");
  const rest = list.filter(c => c.weight !== "note").length - grave.slice(0, 2).length;
  if (grave.length === 0 && rest <= 0) return null;
  return (
    <div className="objections">
      {grave.slice(0, 2).map(c => (
        <p key={c.kind} className="objection small">
          {said(c.text)}
        </p>
      ))}
      {rest > 0 ? (
        <Button look="quiet" small onPress={() => goTo("doubts")}>
          {t(grave.length > 0 ? "doubts.more" : "doubts.some", { n: rest })}
        </Button>
      ) : null}
    </div>
  );
}

function Candidates() {
  const t = useT();
  const { list, loading, failure, chosen } = useCandidates();
  if (failure) return <p className="empty small attention">{failure}</p>;
  if (!list || list.items.length === 0) return null;
  const more = list.total - list.items.length;
  return (
    <div className="scroll candidates" aria-busy={loading}>
      <p className="small soft candidates-order">{list.unranked ? said(list.unranked) : t("candidates.ordered")}</p>
      <ol>
        {list.items.map((candidate, i) => (
          <CandidateItem
            key={candidate.key}
            candidate={candidate}
            place={i + 1}
            usual={list.usual_outside ?? 0}
            chosen={chosen.includes(candidate.key)}
          />
        ))}
      </ol>
      {more > 0 ? <p className="empty small soft">{t("candidates.more", { n: more })}</p> : null}
    </div>
  );
}

function CandidateItem({
  candidate,
  place,
  chosen,
  usual,
}: {
  candidate: Candidate;
  place: number;
  chosen: boolean;
  /** So many carbons outside their range are nothing special in a right structure. */
  usual: number;
}) {
  const t = useT();
  const at = useProject(s => {
    const entity = candidate.largest_at ? s.entities.get(candidate.largest_at) : undefined;
    return entity?.type === "atom" ? (entity as Atom).shift : null;
  });
  return (
    <li className="candidate" data-chosen={chosen || undefined}>
      <Structure candidate={candidate} label={t("candidates.name", { n: place, smiles: candidate.smiles })} />
      <div className="candidate-text small">
        {candidate.mean !== null ? (
          <p>
            <strong>{t("candidates.mean", { mean: ppm(candidate.mean, 1) })}</strong>
          </p>
        ) : null}
        {candidate.largest !== null && at !== null ? (
          <p>{t("candidates.largest", { largest: ppm(candidate.largest, 1), at: ppm(at) })}</p>
        ) : null}
        {candidate.outside > 0 ? (
          <p className={candidate.outside > usual ? "attention" : "soft"}>
            {t("candidates.outside", { n: candidate.outside, m: candidate.compared })}
          </p>
        ) : null}
        {candidate.tied ? <p className="attention">{t("candidates.tied")}</p> : null}
        <ToggleButton className="button quiet small" isSelected={chosen} onChange={() => choose(candidate.key)}>
          {t("candidates.compare")}
        </ToggleButton>
      </div>
    </li>
  );
}
