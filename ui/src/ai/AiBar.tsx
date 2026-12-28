/** What the AI is doing and why, in the place of the next question, with the means to stop, correct or replace it. */
import { type FormEvent, type ReactNode, useState } from "react";
import { ToggleButton } from "react-aria-components";
import { decide, follow, goOn, handBack, isLive, pause, resume, say, stop, takeOver, useAi, useRun } from "../core/ai";
import { useProject } from "../core/project";
import type { AiRun } from "../generated/AiRun";
import { type Key, said, tr, useT } from "../i18n";
import { texts } from "../i18n/texts";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import "./ai.css";

function doing(tool: string): string {
  const key = `ai.tool.${tool.replace(/\W/g, "_")}`;
  return tr((key in texts ? key : "ai.tool.other") as Key);
}

/** The sentence under a state that needs explaining. */
function explained(run: AiRun): string | null {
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
      return state.resets_at
        ? tr("ai.quotaResets", {
            time: new Date(state.resets_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
          })
        : null;
    case "refused":
      return state.explanation;
    case "not_ready":
    case "failed":
      return said(state.text);
    default:
      return null;
  }
}

/** The last whole sentence of what it said: enough to know what is going on. */
function lastWords(text: string): string {
  const line =
    text
      .replace(/[*_`#>]+/g, "")
      .trim()
      .split(/\n+/)
      .at(-1) ?? "";
  const sentences = line.match(/[^.!?]+[.!?]+(?=\s|$)/g);
  return (sentences?.slice(-2).join("") ?? line).trim();
}

export function AiBar({ run, putAside }: { run: AiRun; putAside: () => void }): ReactNode {
  const t = useT();
  const { said: words, tool, thought, retrying, follow: following } = useAi();
  const state = run.state.state;
  const latest = words.findLast(w => w.by === "ai")?.text ?? "";
  const live = isLive(run);
  if (run.state.state === "asking") return <Question run={run} />;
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
        <p className="ai-latest">{explained(run) ?? lastWords(latest)}</p>
      </div>
      <Cost run={run} />
      <span className="guide-actions">
        {state === "running" ? (
          <>
            <ToggleButton className="button quiet small" isSelected={following} onChange={follow}>
              {t("ai.follow")}
            </ToggleButton>
            <Button small onPress={() => void pause()}>
              {t("ai.pause")}
            </Button>
            <Button small onPress={() => void takeOver()}>
              {t("ai.takeOver")}
            </Button>
          </>
        ) : null}
        {state === "paused" ? (
          <Button small look="primary" onPress={() => void goOn()}>
            {t("ai.goOn")}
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
            {state !== "finished" ? (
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

function Cost({ run }: { run: AiRun }) {
  const t = useT();
  const latest = useAi(a => a.usage);
  const usage = latest ?? run.usage;
  const usd = usage.cost_usd?.toFixed(2);
  const tokens = usage.input_tokens + usage.output_tokens + usage.cache_read_tokens + usage.cache_write_tokens;
  if (tokens === 0) return null;
  if (usage.basis === "billed" && usd) {
    return (
      <span className="ai-cost small soft" title={t("ai.costBilled", { usd })}>
        {t("ai.cost", { usd })}
      </span>
    );
  }
  return (
    <span
      className="ai-cost small soft"
      title={usage.basis === "list_price" && usd ? t("ai.costPlan", { usd }) : t("ai.tokensHint")}
    >
      {t("ai.tokens", { n: Math.max(1, Math.round(tokens / 1000)) })}
    </span>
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
          <strong>{t("ai.asking")}</strong>
        </p>
        <p>{run.state.question}</p>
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

/** The guide, unless an AI is at work or has just ended. */
export function GuideOrAi({ guide }: { guide: ReactNode }): ReactNode {
  const run = useRun();
  const [aside, setAside] = useState<string | null>(null);
  // Who looks back is asked nothing, but a run that goes on in the meantime can be stopped.
  const past = useProject(s => s.past !== null);
  if (past && !(run && isLive(run))) return <span className="guide" />;
  if (!run || (run.id === aside && !isLive(run))) return guide;
  return <AiBar run={run} putAside={() => setAside(run.id)} />;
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
