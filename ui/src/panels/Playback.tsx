/**
 * The strip shown while the window looks back: which step, who did it and why, what was said before it, and the means to go
 * on, play or return. It stands above everything so that nobody takes the past for the present.
 */
import { useEffect, useState } from "react";
import { Slider, SliderThumb, SliderTrack, ToggleButton } from "react-aria-components";
import { type Said, useAi } from "../core/ai";
import { followSteps, lookBack, toPresent, useSeeking } from "../core/past";
import { useProject } from "../core/project";
import { takenBack, visitor } from "../core/record";
import type { Step } from "../generated/Step";
import { said, useLanguage, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Icon } from "../parts/icons";
import { Prose } from "../parts/Prose";
import "./playback.css";

type Tempo = "slow" | "medium" | "fast";
/** Seconds for a step, and for a hundred letters of what was said. */
const PACE: Record<Tempo, readonly [number, number]> = { slow: [4, 7], medium: [2, 4], fast: [0.6, 0.8] };
const LONGEST = 20;

function pause(tempo: Tempo, words: readonly Said[], step: Step | undefined): number {
  const [each, reading] = PACE[tempo];
  const letters = words.reduce((n, w) => n + w.text.length, step?.why?.length ?? 0);
  return Math.min(each + (reading * letters) / 100, LONGEST) * 1000;
}

export function Playback() {
  const t = useT();
  const past = useProject(s => s.past) ?? 0;
  const place = useSeeking(s => s.to) ?? past;
  const steps = useProject(s => s.steps);
  const words = useAi(s => s.said);
  const [playing, setPlaying] = useState(false);
  const [tempo, setTempo] = useState<Tempo>("medium");
  const [follow, setFollow] = useState(true);
  const last = steps.at(-1)?.step ?? 0;
  const step = steps.find(s => s.step === past);
  // What led to this step; at the end also what was said about the result.
  const before = words.filter(w => !w.look && (w.after === past - 1 || (past === last && w.after >= last)));
  const wait = pause(tempo, before, step);
  useEffect(() => {
    // At the end: the beginning is on its way.
    if (!playing || past >= last) return;
    const timer = window.setTimeout(() => {
      lookBack(past + 1);
      if (past + 1 >= last) setPlaying(false);
    }, wait);
    return () => window.clearTimeout(timer);
  }, [playing, past, last, wait]);
  const go = (to: number) => {
    setPlaying(false);
    lookBack(to);
  };
  return (
    <section className="past" aria-label={t("past.title")} data-help="record">
      <div className="past-where">
        <p>
          <strong>{t("past.title")}</strong>{" "}
          <span className="small">{past === 0 ? t("past.start") : t("past.step", { n: past, m: last })}</span>
        </p>
        <Slider
          className="slider past-slider"
          aria-label={t("past.slider")}
          minValue={0}
          maxValue={last}
          value={place}
          onChange={value => go(value)}
        >
          <SliderTrack className="slider-track">
            <SliderThumb className="slider-thumb" />
          </SliderTrack>
        </Slider>
        <div className="past-keys">
          <Button
            small
            aria-label={t("past.first")}
            hint={t("past.first")}
            isDisabled={place === 0}
            onPress={() => go(0)}
          >
            <Icon name="first" />
          </Button>
          <Button
            small
            aria-label={t("past.earlier")}
            hint={t("past.earlier")}
            isDisabled={place === 0}
            onPress={() => go(place - 1)}
          >
            <Icon name="earlier" />
          </Button>
          <Button
            small
            aria-label={t(playing ? "past.pause" : "past.play")}
            hint={t(playing ? "past.pause" : "past.play")}
            onPress={() => {
              // At the end it starts again.
              if (!playing && past >= last) lookBack(0);
              setPlaying(!playing);
            }}
          >
            <Icon name={playing ? "pause" : "play"} />
          </Button>
          <Button
            small
            aria-label={t("past.later")}
            hint={t("past.later")}
            isDisabled={place >= last}
            onPress={() => go(place + 1)}
          >
            <Icon name="later" />
          </Button>
          <Choose
            label={t("past.tempo")}
            hideLabel
            value={tempo}
            options={[
              { key: "slow", text: t("past.slow") },
              { key: "medium", text: t("past.medium") },
              { key: "fast", text: t("past.fast") },
            ]}
            onChange={setTempo}
          />
          <ToggleButton
            className="button quiet small"
            isSelected={follow}
            onChange={on => {
              setFollow(on);
              followSteps(on);
            }}
          >
            {t("ai.follow")}
          </ToggleButton>
        </div>
      </div>
      <div className="past-what" aria-live={playing ? "off" : "polite"}>
        {step ? <StepTold step={step} back={takenBack(steps).has(step.step)} /> : <p>{t("past.empty")}</p>}
        {before.map(w => (
          <div key={w.key} className="past-said selectable" data-by={w.by}>
            <strong>{t(w.by === "user" ? "record.you" : "record.ai")}:</strong>{" "}
            {w.by === "ai" ? <Prose text={w.text} /> : w.text}
          </div>
        ))}
      </div>
      <Button look="primary" onPress={toPresent}>
        {t("past.present")}
      </Button>
    </section>
  );
}

function StepTold({ step, back }: { step: Step; back: boolean }) {
  const t = useT();
  const language = useLanguage(s => s.language);
  const { actor } = step;
  const at = new Date(step.at);
  const outside = visitor(actor);
  const program = outside ? t("outside.who", { name: outside }) : t("record.ai");
  const who = actor.who === "human" ? t("record.you") : actor.who === "ai" ? program : t("record.app");
  return (
    <>
      <p className="small soft">
        <span className="past-who" data-who={actor.who} title={actor.who === "ai" ? actor.model : undefined}>
          {who}
        </span>{" "}
        {Number.isNaN(at.getTime())
          ? step.at
          : at.toLocaleString(language === "de" ? "de-DE" : "en-GB", { dateStyle: "medium", timeStyle: "short" })}
        {back ? ` · ${t("past.takenBack")}` : ""}
      </p>
      <p>
        <strong>{said(step.text)}</strong>
      </p>
      {step.why ? <p className="selectable">{step.why}</p> : null}
    </>
  );
}
