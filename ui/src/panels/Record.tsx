/** The common record of people and AI: every step, and what was said in between. */
import { Fragment, useEffect, useRef } from "react";
import { SayLine } from "../ai/AiBar";
import { useAi } from "../core/ai";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { setPreferences, usePreferences } from "../core/preferences";
import { useProject } from "../core/project";
import { hover, pickMany } from "../core/selection";
import type { Step } from "../generated/Step";
import { said, useT } from "../i18n";
import { Button, Section } from "../parts";
import { Icon } from "../parts/icons";

export function RecordPanel() {
  const t = useT();
  const steps = useProject(s => s.steps);
  const words = useAi(s => s.said);
  const open = usePreferences(s => s.layout.record_open);
  const list = useRef<HTMLOListElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow what is new
  useEffect(() => {
    // Only this list, not the column it may be part of.
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [steps.length, words.length, open]);
  const shown = steps.slice(-300);
  const first = shown[0]?.step ?? 0;
  const between = (after: number) => words.filter(w => w.after === after || (after === first && w.after < first));
  const last = steps.at(-1);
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
  // Folded, it still says what happened last: the live view of an AI must not vanish.
  if (!open) {
    return (
      <Section title={t("record.title")} grow={0} help="record" end={fold}>
        {last ? (
          <p className="record-last small" aria-live="polite">
            {said(last.text)}
          </p>
        ) : null}
        <SayLine />
      </Section>
    );
  }
  return (
    <Section title={t("record.title")} grow={2} help="record" end={fold}>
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
                  {w.text}
                </li>
              ))}
            </Fragment>
          ))}
        </ol>
      )}
      <SayLine />
    </Section>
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
