/** What the AI is doing and why, in the place of the next question, with the means to stop, correct or replace it. */
import { type FormEvent, type ReactNode, useEffect, useState } from "react";
import { ToggleButton } from "react-aria-components";
import { decide, follow, goOn, handBack, isLive, pause, resume, say, stop, takeOver, useAi, useRun } from "../core/ai";
import { useIsAsked, useTurn } from "../core/asking";
import { useFormulaOffers } from "../core/formulaOffers";
import { useProject } from "../core/project";
import { openDialog, useStage } from "../core/stage";
import { quotaSaid } from "../core/when";
import type { AiRun } from "../generated/AiRun";
import type { Wish } from "../generated/Wish";
import { type Key, said, tr, useT } from "../i18n";
import { texts } from "../i18n/texts";
import { FormulaQuestion } from "../panels/FormulaQuestion";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { Cost, RaiseLimit } from "./Limit";
import { type Look, partSaid } from "./looks";
import { lastWords } from "./words";
import "./ai.css";

function doing({ tool, input }: Look): string {
  const key = `ai.tool.${tool.replace(/\W/g, "_")}`;
  const what = tr((key in texts ? key : "ai.tool.other") as Key);
  const part = partSaid(input, useProject.getState().entities);
  return part ? `${what}: ${part}` : what;
}

/** The sentence under a state that needs explaining. */
export function explained(run: AiRun): string | null {
  const state = run.state;
  switch (state.state) {
    case "not_signed_in":
    case "offline":
    case "interrupted":
    case "unavailable":
    case "taken_over":
      return tr(`ai.${state.state}Text`);
    case "other_model":
      return tr("ai.other_modelText", { asked: state.asked, got: state.got });
    case "quota_used_up":
      return quotaSaid(state.resets_at);
    case "refused":
      // Projects of earlier versions kept only the word of the service.
      return said(state.text) || state.explanation;
    case "limit_reached":
      return tr("ai.limit_reachedText");
    case "not_ready":
    case "failed":
      return said(state.text);
    default:
      return null;
  }
}

export function AiBar({
  run,
  putAside,
  mayAsk,
}: {
  run: AiRun;
  putAside: () => void;
  /** Nobody else is asking. */
  mayAsk: boolean;
}): ReactNode {
  const t = useT();
  const { said: words, tool, thought, retrying, follow: following } = useAi();
  const state = run.state.state;
  const latest = words.findLast(w => w.by === "ai" && !w.look)?.text ?? "";
  const live = isLive(run);
  useMinutes(state === "quota_used_up");
  const [limiting, setLimiting] = useState(false);
  if (run.state.state === "asking" && mayAsk) return <Question run={run} />;
  const why = state === "asking" ? t("ai.asksNext") : explained(run);
  const busy = retrying ? t("ai.waiting") : tool ? doing(tool) : thought ? t("ai.thinking") : "";
  return (
    <section className="ai-bar" data-state={state} aria-label={t("ai.running")}>
      <span className="ai-mark" data-busy={state === "running" || undefined} aria-hidden="true" />
      <div className="ai-words" aria-live="polite">
        <p className="ai-head">
          <strong>
            {run.role === "reviewer" ? `${t("ai.reviewer")}: ` : ""}
            {t(`ai.${state}` as Key)}
          </strong>
          {state === "running" && busy ? <span className="soft small">{busy}</span> : null}
        </p>
        {live && limiting ? (
          <RaiseLimit key={run.id} run={run} done={() => setLimiting(false)} />
        ) : (
          <p className={why ? undefined : "ai-latest"}>{why ?? lastWords(latest)}</p>
        )}
      </div>
      <InUse run={run}>
        {live ? (
          <Button small look="quiet" aria-expanded={limiting} onPress={() => setLimiting(!limiting)}>
            {t("ai.changeLimit")}
          </Button>
        ) : null}
      </InUse>
      <span className="guide-actions">
        {state === "running" ? (
          <>
            <ToggleButton className="button quiet small" isSelected={following} onChange={follow}>
              {t("ai.follow")}
            </ToggleButton>
            <Button small onPress={() => void pause()}>
              {t("ai.pause")}
            </Button>
          </>
        ) : null}
        {state === "paused" ? (
          <Button small look="primary" onPress={() => void goOn()}>
            {t("ai.goOn")}
          </Button>
        ) : null}
        {state === "running" || state === "paused" ? (
          <Button small hint={t("ai.taken_overText")} onPress={() => void takeOver()}>
            {t("ai.takeOver")}
          </Button>
        ) : null}
        {state === "taken_over" ? (
          <Button small look="primary" onPress={() => void handBack()}>
            {t("ai.handBack")}
          </Button>
        ) : null}
        {live ? (
          <Button small look="quiet" hint={t("ai.stopHint")} onPress={() => void stop()}>
            {t("ai.stop")}
          </Button>
        ) : (
          <>
            {state === "limit_reached" ? <RaiseLimit key={run.id} run={run} /> : null}
            {state !== "finished" && state !== "limit_reached" ? (
              <Button small onPress={() => void resume(run.id)}>
                {t("ai.goOn")}
              </Button>
            ) : null}
            <Button look="quiet" small aria-label={t("ai.dismiss")} hint={t("ai.dismiss")} onPress={putAside}>
              <Icon name="close" />
            </Button>
          </>
        )}
      </span>
    </section>
  );
}

/** Draws anew every minute: “today” and “tomorrow” change while a window stays open. */
function useMinutes(on: boolean): void {
  const [, turn] = useState(0);
  useEffect(() => {
    if (!on) return;
    const timer = window.setInterval(() => turn(n => n + 1), 60_000);
    return () => window.clearInterval(timer);
  }, [on]);
}

/** Which model it is, in every state of a run, with the way to its instructions. */
function ModelName({ run }: { run: AiRun }) {
  const t = useT();
  const effort = run.effort ? `, ${t("ai.effort")}: ${run.effort}` : "";
  return (
    <Button
      look="quiet"
      small
      className="ai-model"
      aria-label={t("ai.modelOf", { model: run.model })}
      hint={`${run.model}${effort}. ${t("ai.modelHint", { provider: run.provider })}`}
      onPress={() => openDialog("instructions", run.id)}
    >
      {run.model}
    </Button>
  );
}

/** The model, and below it what the run has used. */
function InUse({ run, children }: { run: AiRun; children?: ReactNode }) {
  return (
    <span className="ai-in-use">
      <span className="ai-in-use-head">
        <ModelName run={run} />
        {children}
      </span>
      <Cost run={run} />
    </span>
  );
}

/** What would change of a person's decisions, why, and what they had decided. */
function WishText({ wish }: { wish: Wish }) {
  const t = useT();
  const step = useProject(s => s.steps.find(x => x.step === wish.step));
  return (
    <>
      {wish.changes.length === 0 ? <p>{said(wish.text)}</p> : null}
      <ul className="ai-changes">
        {wish.changes.map((c, i) => (
          <li key={i}>
            {said(c.what)}: <del>{said(c.before)}</del> <span aria-hidden="true">→</span>{" "}
            <span className="visually-hidden">{t("ai.becomes")}</span> <ins>{said(c.after)}</ins>
          </li>
        ))}
        {wish.more > 0 ? <li>{t("ai.moreChanges", { n: wish.more })}</li> : null}
      </ul>
      <p>
        <span className="soft">{t("ai.why")}</span> {wish.why || t("ai.noReason")}
      </p>
      {step ? (
        <p className="small soft">
          {t("ai.yourDecision", { n: step.step })}
          {step.why ? ` ${t("ai.yourReason", { why: step.why })}` : ""}
        </p>
      ) : null}
    </>
  );
}

function Question({ run }: { run: AiRun }) {
  const t = useT();
  const [answer, setAnswer] = useState("");
  if (run.state.state !== "asking") return null;
  const wants = run.state.wants;
  const send = async (e: FormEvent) => {
    e.preventDefault();
    if (wants) await decide(false, answer);
    else if (await say(answer)) setAnswer("");
  };
  return (
    <form className="ai-bar ai-question" data-state="asking" onSubmit={e => void send(e)} aria-label={t("ai.asking")}>
      <span className="ai-mark" aria-hidden="true" />
      <div className="ai-words" role="alert">
        <p className="ai-head">
          <strong>{t(wants ? "ai.wants" : "ai.asking")}</strong>
          <ModelName run={run} />
        </p>
        {wants ? <WishText wish={wants} /> : <p>{run.state.question}</p>}
      </div>
      <input
        className="ai-answer"
        value={answer}
        onChange={e => setAnswer(e.target.value)}
        aria-label={t(wants ? "ai.remark" : "ai.answer")}
        placeholder={t(wants ? "ai.remark" : "ai.answer")}
      />
      <span className="guide-actions">
        {wants ? (
          <>
            <Button small look="primary" onPress={() => void decide(true)}>
              {t("ai.yes")}
            </Button>
            <Button small type="submit">
              {t("ai.no")}
            </Button>
          </>
        ) : (
          <Button small look="primary" type="submit" isDisabled={!answer.trim()}>
            {t("ai.send")}
          </Button>
        )}
        <Button small look="quiet" hint={t("ai.stopHint")} onPress={() => void stop()}>
          {t("ai.stop")}
        </Button>
      </span>
    </form>
  );
}

/** The line at the top: the one question that is open, or the AI at work, or the guide. */
export function GuideOrAi({ guide }: { guide: ReactNode }): ReactNode {
  const t = useT();
  const run = useRun();
  const [aside, setAside] = useState<string | null>(null);
  // Who looks back is asked nothing, but a run that goes on in the meantime can be stopped.
  const past = useProject(s => s.past !== null);
  const disputed = useFormulaOffers(s => s.offers.length > 0) && !past;
  // The window that starts an AI puts this question itself, and has a field for a formula that is missing.
  const starting = useStage(s => s.dialog === "ai");
  const live = run !== null && isLive(run);
  const mayAsk = useTurn("ai", live && run.state.state === "asking");
  const formula = useTurn("formula", disputed && !starting);
  const asked = useIsAsked();
  if (formula) {
    return (
      <FormulaQuestion className="guide formula-question">
        {live ? (
          <Button small look="quiet" hint={t("ai.stopHint")} onPress={() => void stop()}>
            {t("ai.stopAi")}
          </Button>
        ) : null}
      </FormulaQuestion>
    );
  }
  if (run && (live || (run.id !== aside && !past))) {
    return <AiBar run={run} putAside={() => setAside(run.id)} mayAsk={mayAsk} />;
  }
  return past || asked || starting ? <span className="guide" /> : guide;
}

/** A line below the record, while a run is going on. */
export function SayLine() {
  const t = useT();
  const run = useRun();
  const [words, setWords] = useState("");
  if (!run || !isLive(run) || run.role === "reviewer" || run.state.state === "asking") return null;
  return (
    <form
      className="say-line"
      onSubmit={e => {
        e.preventDefault();
        void say(words).then(done => {
          if (done) setWords("");
        });
      }}
    >
      <input
        value={words}
        onChange={e => setWords(e.target.value)}
        aria-label={t("ai.sayTo")}
        placeholder={t("ai.sayTo")}
      />
      <Button small type="submit" isDisabled={!words.trim()}>
        {t("ai.send")}
      </Button>
    </form>
  );
}
