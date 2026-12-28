/** The common record of people and AI. */
import { useEffect, useRef } from "react";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { useProject } from "../core/project";
import { hover, pickMany } from "../core/selection";
import type { Step } from "../generated/Step";
import { said, useT } from "../i18n";
import { Button, Section } from "../parts";
import { Icon } from "../parts/icons";

export function RecordPanel() {
  const t = useT();
  const steps = useProject(s => s.steps);
  const list = useRef<HTMLOListElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow the newest step
  useEffect(() => {
    // Only this list, not the column it may be part of.
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [steps.length]);
  return (
    <Section title={t("record.title")} grow={2} help="record">
      {steps.length === 0 ? (
        <p className="empty soft">{t("record.none")}</p>
      ) : (
        <ol className="scroll record" ref={list}>
          {steps.slice(-300).map(step => (
            <StepRow key={step.step} step={step} />
          ))}
        </ol>
      )}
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
