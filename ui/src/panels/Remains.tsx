/** What is left: the number of structures after every step, always with its unit and never looking more certain than it is. */
import { ToggleButton } from "react-aria-components";
import { useVerdict } from "../ai/Reviews";
import { useConditions } from "../conditions/data";
import { act } from "../core/actionList";
import { choose, nameOf, useCandidates } from "../core/candidates";
import { useChecks } from "../core/checks";
import { run } from "../core/client";
import { useFromFile } from "../core/fromFile";
import { attempt } from "../core/notice";
import { useAll, useProject } from "../core/project";
import { remaining } from "../core/remaining";
import { useRunByHand } from "../core/shown";
import { goTo, openDialog } from "../core/stage";
import type { Atom } from "../generated/Atom";
import type { Candidate } from "../generated/Candidate";
import type { Check } from "../generated/Check";
import type { Conclusion } from "../generated/Conclusion";
import { ppm, said, useT } from "../i18n";
import { Behind } from "../insight/Behind";
import { CarbonsCompared } from "../insight/CarbonsCompared";
import { Going, RunGoing } from "../insight/Going";
import { JudgeMark } from "../insight/JudgeLine";
import { Structure } from "../molecule/Structure";
import { Button, Section } from "../parts";
import { ConclusionNow, useConclusion } from "./Conclude";
import { FromFile } from "./FromFile";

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
  const { key, values, tone, more } = remaining(state);
  const reasons = useReasons();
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
        <div className="remains-line">
          <p className={`remains-number ${tone === "plain" ? "" : tone}`}>{t(key, values)}</p>
          {state?.is === "done" && state.outcome === "solutions" && state.assignments > state.structures ? (
            <p className="small soft">{t("remains.assignments", { n: state.assignments })}</p>
          ) : null}
        </div>
        {state?.is === "searching" ? <Going time={state.time} text={state.text} /> : null}
        {reasons.map(c => (
          <p key={c.text.en} className="small">
            {said(c.text)}
          </p>
        ))}
        {more && reasons.length === 0 ? <p className="small">{t(more)}</p> : null}
        {state?.is === "unlike" ? <p className="small">{said(state.text)}</p> : null}
        {state?.is === "by_hand" ? <ByHand /> : null}
        {state?.is === "off" ? (
          <p>
            <Button small onPress={() => act("search.now")}>
              {t("action.searchNow")}
            </Button>
          </p>
        ) : null}
        {state?.is === "done" && state.message ? <p className="small selectable">{said(state.message)}</p> : null}
      </div>
      <ConclusionNow />
      <Objections />
      <Candidates />
    </Section>
  );
}

/** Why nothing can fit, in the same words as under Doubts, as far as the app knows more than the headline says. */
function useReasons(): readonly Check[] {
  const outcome = useProject(s => (s.live?.state.is === "done" ? s.live.state.outcome : null));
  const list = useChecks(s => s.list);
  if (outcome !== "refused" && outcome !== "no_solution") return [];
  return list.filter(c => c.kind === "nothing_fits" && (outcome === "refused" || c.refs.length > 0)).slice(0, 2);
}

/** How many demands there are besides the correlations; the way to them. */
function OpenConditions() {
  const t = useT();
  // Bredt’s rule is always there unless somebody switches it off.
  const n = useConditions(s => s.names.filter(c => c.id !== "bredt").length);
  return (
    <Button look="quiet" small onPress={() => openDialog("conditions")}>
      {n === 0 ? t("conditions.none") : t("conditions.open", { n })}
    </Button>
  );
}

/** The search does not follow a text written by hand; it is started, and one press leads back. */
function ByHand() {
  const t = useT();
  const last = useRunByHand();
  const running = useProject(s => [...s.jobs.values()].some(j => j.kind === "search"));
  const found = last
    ? remaining({
        is: "done",
        outcome: last.outcome,
        structures: last.structures,
        assignments: last.solutions,
        seconds: last.seconds,
        message: null,
      })
    : null;
  return (
    <>
      {running ? (
        <p>
          {t("search.running")} <RunGoing />
        </p>
      ) : found ? (
        <p>{t(found.key, found.values)}</p>
      ) : null}
      <p className="remains-actions">
        <Button small isDisabled={running} onPress={() => void attempt(run("search.start", { long_range: null }))}>
          {t("input.run")}
        </Button>
        <Button small onPress={() => act("input.back")}>
          {t("input.back")}
        </Button>
      </p>
    </>
  );
}

/** The gravest things in full, the rest as a number: whoever sees the result has to see these. */
function Objections() {
  const t = useT();
  const list = useChecks(s => s.list);
  // What the headline already says is not said twice.
  const grave = list.filter(c => c.weight === "objection" && c.kind !== "incomplete" && c.kind !== "nothing_fits");
  const rest = list.filter(c => c.weight !== "note").length - grave.slice(0, 2).length;
  return (
    <div className="objections">
      {grave.slice(0, 2).map(c => (
        <p key={`${c.kind} ${c.text.en}`} className="objection small">
          {said(c.text)}
        </p>
      ))}
      <p className="remains-ways">
        {rest > 0 ? (
          <Button look="quiet" small onPress={() => goTo("doubts")}>
            {t(grave.length > 0 ? "doubts.more" : "doubts.some", { n: rest })}
          </Button>
        ) : null}
        <OpenConditions />
      </p>
    </div>
  );
}

function Candidates() {
  const t = useT();
  const { list, loading, failure, chosen, problem } = useCandidates();
  const present = useProject(s => s.live?.problem);
  const conclusion = useConclusion();
  const fromFile = useFromFile(s => (s.file ? nameOf(s.file.structure) : null));
  const brought = useFromFile(s => s.file !== null || s.failure !== null);
  if (failure || !list || list.items.length === 0) {
    return (
      <>
        {failure ? <p className="empty small attention">{failure}</p> : null}
        {brought ? (
          <div className="scroll candidates">
            <FromFile />
          </div>
        ) : null}
      </>
    );
  }
  const more = list.total - list.items.length;
  const stale = problem !== present;
  return (
    <div className="scroll candidates" aria-busy={loading} data-stale={stale || undefined}>
      <FromFile />
      {stale ? <p className="small attention candidates-order">{t("candidates.stale")}</p> : null}
      <p className="small soft candidates-order">{list.unranked ? said(list.unranked) : t("candidates.ordered")}</p>
      <ol>
        {list.items.map((candidate, i) => (
          <CandidateItem
            // Tautomers are candidates of their own, but can share an InChIKey.
            key={nameOf(candidate)}
            candidate={candidate}
            place={i + 1}
            usual={list.usual_outside ?? 0}
            chosen={chosen.includes(nameOf(candidate))}
            concluded={candidate.key === conclusion?.key && candidate.smiles === conclusion.smiles ? conclusion : null}
            fromFile={nameOf(candidate) === fromFile}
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
  concluded,
  usual,
  fromFile,
}: {
  candidate: Candidate;
  place: number;
  chosen: boolean;
  /** The conclusion, if it names this one. */
  concluded: Conclusion | null;
  /** The opened file names the same structure. */
  fromFile: boolean;
  /** So many carbons outside their range are nothing special in a right structure. */
  usual: number;
}) {
  const t = useT();
  const refuted = useVerdict(concluded ?? undefined) === "refuted";
  const at = useProject(s => {
    const entity = candidate.largest_at ? s.entities.get(candidate.largest_at) : undefined;
    return entity?.type === "atom" ? (entity as Atom).shift : null;
  });
  return (
    <li className="candidate" data-chosen={chosen || undefined}>
      {/* The figures come first: they tell whether even the best one is good enough, and must never be cut off. */}
      <div className="candidate-head">
        <span className="candidate-place">{place}</span>
        {candidate.mean !== null ? <strong>{t("candidates.average", { mean: ppm(candidate.mean, 1) })}</strong> : null}
        <ToggleButton className="button quiet small" isSelected={chosen} onChange={() => choose(nameOf(candidate))}>
          {t("candidates.compare")}
        </ToggleButton>
      </div>
      <div className="candidate-text small">
        {concluded ? (
          <p className="candidate-concluded" data-refuted={refuted || undefined}>
            {refuted ? <strong className="alarm">{t("conclude.refuted")}</strong> : null}{" "}
            {t(concluded.origin.from === "ai" ? "conclude.byAi" : "conclude.now")}
          </p>
        ) : null}
        {fromFile ? <p className="candidate-concluded">{t("fromFile.title")}</p> : null}
        {candidate.largest !== null && at !== null ? (
          <p>{t("candidates.largest", { largest: ppm(candidate.largest, 1), at: ppm(at) })}</p>
        ) : null}
        <CarbonsCompared candidate={candidate} usual={usual} />
        <Behind candidate={candidate} />
        <JudgeMark candidate={nameOf(candidate)} />
        {candidate.tied ? <p className="attention">{t("candidates.tied")}</p> : null}
      </div>
      <Structure candidate={candidate} label={t("candidates.name", { n: place, smiles: candidate.smiles })} />
    </li>
  );
}
