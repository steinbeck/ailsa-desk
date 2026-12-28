/**
 * The tour: a strip below the top bar, never over the work. It explains one step, points at the place, waits until the case
 * itself shows that the step is done, and then says what came of it.
 */
import { useEffect, useState } from "react";
import { toggleSide } from "../around/layout";
import { useCandidates } from "../core/candidates";
import { useProject } from "../core/project";
import { useSelection } from "../core/selection";
import { goTo, useStage } from "../core/stage";
import { type Key, useT } from "../i18n";
import { QuestionActions, useQuestion } from "../panels/Guide";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { finishTour, leaveTour, toStep, useTouring } from "./state";
import { STEPS, type TourStep } from "./steps";

export function Tour() {
  const name = useTouring();
  // The state of the case decides what is done.
  useProject();
  const index = STEPS.findIndex(s => s.name === name);
  const step = STEPS[index];
  if (!step) return null;
  return <Strip key={step.name} step={step} index={index} />;
}

function Strip({ step, index }: { step: TourStep; index: number }) {
  const t = useT();
  useStage();
  useSelection();
  useCandidates();
  const [working, setWorking] = useState(false);
  const last = index === STEPS.length - 1;
  const done = step.done();
  const asked = useQuestion();
  // What the line at the top would offer now; it is silent during the tour, so its buttons are here.
  const offer = step.asks && asked?.key.startsWith(step.asks) ? asked : null;
  useEffect(() => {
    if (step.view) goTo(step.view);
    if (step.side) toggleSide(step.side, true);
  }, [step]);
  usePointAt(done ? null : step.target);
  const text = (part: "title" | "about" | "do" | "done") => t(`tour.${step.name}.${part}` as Key, step.values?.());
  const go = (to: number) => {
    const next = STEPS[to];
    if (next) toStep(next.name);
  };
  return (
    <section className="tour" aria-label={t("tour.name")} data-help="tour">
      <div className="tour-about">
        <p className="small soft">{t("tour.place", { n: index + 1, m: STEPS.length })}</p>
        <h2>{text("title")}</h2>
        <p className="tour-text">{text("about")}</p>
      </div>
      <div className="tour-do">
        <p aria-live="polite" data-done={(done && !last) || undefined}>
          {done && !last ? <Icon name="check" /> : null}
          <span>{text(done && !last ? "done" : "do")}</span>
        </p>
        <div className="tour-buttons">
          {done ? null : offer ? (
            <span className="guide tour-offer">
              <QuestionActions question={offer} />
            </span>
          ) : (
            <Button
              small
              isDisabled={working}
              onPress={async () => {
                setWorking(true);
                await step.perform();
                setWorking(false);
              }}
            >
              {t("tour.doIt")}
            </Button>
          )}
          <span className="tour-ways">
            {index > 0 ? (
              <Button small look="quiet" onPress={() => go(index - 1)}>
                {t("tour.back")}
              </Button>
            ) : null}
            <Button
              small
              look={done ? "primary" : "plain"}
              isDisabled={!done}
              onPress={() => (last ? finishTour() : go(index + 1))}
            >
              {t(last ? "tour.finish" : "tour.next")}
            </Button>
          </span>
          <Button small look="quiet" aria-label={t("tour.stop")} hint={t("tour.stop")} onPress={leaveTour}>
            <Icon name="close" />
          </Button>
        </div>
      </div>
    </section>
  );
}

/** Marks the place where the next move is made. Places come and go with the case, so it is looked up again and again. */
function usePointAt(target: (() => string | null) | null): void {
  useEffect(() => {
    let marked: Element | null = null;
    const look = () => {
      const selector = target?.() ?? null;
      const now = selector ? document.querySelector(selector) : null;
      if (now === marked && (!now || now.hasAttribute("data-tour-here"))) return;
      marked?.removeAttribute("data-tour-here");
      now?.setAttribute("data-tour-here", "");
      if (now && now !== marked) now.scrollIntoView({ block: "nearest", inline: "nearest" });
      marked = now;
    };
    look();
    const timer = window.setInterval(look, 250);
    return () => {
      window.clearInterval(timer);
      marked?.removeAttribute("data-tour-here");
    };
  }, [target]);
}
