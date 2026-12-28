/** The common record of people and AI: every step, and what was said in between. */
import { Fragment, useEffect, useRef, useState } from "react";
import { Radio, RadioGroup } from "react-aria-components";
import { SayLine } from "../ai/AiBar";
import { useAi } from "../core/ai";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { setPreferences, usePreferences } from "../core/preferences";
import { useProject } from "../core/project";
import { hover, pickMany } from "../core/selection";
import type { Step } from "../generated/Step";
import { said, useT } from "../i18n";
import { RoundList } from "../insight/RoundList";
import { Button, Section } from "../parts";
import { Icon } from "../parts/icons";
import { Prose } from "../parts/Prose";

type Shown = "steps" | "rounds";

/** Every step, or the searches with what changed between them; folded, only what happened last. */
export function RecordPanel() {
  const t = useT();
  const [shown, setShown] = useState<Shown>("steps");
  const open = usePreferences(s => s.layout.record_open);
  const fold = (
    <Button
      look="quiet"
      small
      aria-expanded={open}
      aria-label={t(open ? "record.fold" : "record.unfold")}
      hint={t(open ? "record.fold" : "record.unfold")}
      onPress={() => void setPreferences({ layout: { record_open: !open } })}
    >
      <Icon name={open ? "down" : "up"} />
    </Button>
  );
  if (!open) {
    return (
      <Section title={t("record.title")} grow={0} help="record" end={fold}>
        <Latest />
        <SayLine />
      </Section>
    );
  }
  return (
    <Section
      title={t("record.title")}
      grow={2}
      help="record"
      end={
        <>
          <RadioGroup
            className="segments small"
            aria-label={t("rounds.which")}
            orientation="horizontal"
            value={shown}
            onChange={v => setShown(v as Shown)}
          >
            <Radio value="steps" className="segment segment-radio">
              {t("rounds.steps")}
            </Radio>
            <Radio value="rounds" className="segment segment-radio">
              {t("rounds.title")}
            </Radio>
          </RadioGroup>
          {fold}
        </>
      }
    >
      {shown === "steps" ? <Steps /> : <RoundList />}
      <SayLine />
    </Section>
  );
}

/** What happened last: the live view of an AI must not vanish with the list. */
function Latest() {
  const last = useProject(s => s.steps.at(-1));
  return last ? (
    <p className="record-last small" aria-live="polite">
      {said(last.text)}
    </p>
  ) : null;
}

function Steps() {
  const t = useT();
  const steps = useProject(s => s.steps);
  const words = useAi(s => s.said);
  const list = useRef<HTMLOListElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow what is new
  useEffect(() => {
    // Only this list, not the column it may be part of.
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [steps.length, words.length]);
  const shown = steps.slice(-300);
  const first = shown[0]?.step ?? 0;
  const between = (after: number) => words.filter(w => w.after === after || (after === first && w.after < first));
  return (
    <>
      {steps.length === 0 ? (
        <p className="empty soft">{t("record.none")}</p>
      ) : (
        <ol className="scroll record" ref={list}>
          {shown.map(step => (
            <Fragment key={step.step}>
              <StepRow step={step} />
              {between(step.step).map(w => (
                <li key={w.key} className="spoken" data-by={w.by}>
                  {w.by === "user" ? <strong>{t("ai.you")}: </strong> : null}
                  {w.by === "ai" ? <Prose text={w.text} /> : w.text}
                </li>
              ))}
            </Fragment>
          ))}
        </ol>
      )}
    </>
  );
}

function StepRow({ step }: { step: Step }) {
  const t = useT();
  const undone = useProject(s =>
    s.steps.some(x => (x.kind.kind === "undo" || x.kind.kind === "withdraw") && x.kind.of === step.step),
  );
  const { actor } = step;
  // Programs from outside have names of their own; see `crates/desk-app/src/ai/visitors.rs`.
  const outside = actor.who === "ai" && actor.run.startsWith("mcp:") ? actor.run.slice(4) : null;
  const who = outside ? t("outside.who", { name: outside }) : actor.who === "ai" ? t("record.ai") : null;
  return (
    <li className="step" data-who={step.actor.who} data-undone={undone || undefined}>
      <button
        type="button"
        className="step-main"
        onClick={() => pickMany(step.about)}
        onPointerEnter={() => hover(step.about[0] ?? null)}
        onPointerLeave={() => hover(null)}
      >
        {who ? <span className="step-who">{who}</span> : null}
        <span>{said(step.text)}</span>
        {step.why ? <span className="step-why soft">{step.why}</span> : null}
      </button>
      {step.kind.kind === "do" && !undone && step.actor.who !== "app" ? (
        <Button
          look="quiet"
          small
          className="step-back"
          aria-label={t("record.withdraw")}
          hint={t("record.withdraw")}
          onPress={() => void attempt(request("withdraw", { step: step.step }))}
        >
          <Icon name="undo" />
        </Button>
      ) : null}
    </li>
  );
}
