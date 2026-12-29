/** The common record of people and AI: every step, and what was said in between. */
import { useEffect, useMemo, useRef, useState } from "react";
import { Radio, RadioGroup, ToggleButton } from "react-aria-components";
import { SayLine } from "../ai/AiBar";
import { type Look, lookSaid, looksSaid } from "../ai/looks";
import { type Said, useAi } from "../core/ai";
import { request } from "../core/client";
import { nameOf } from "../core/names";
import { attempt } from "../core/notice";
import { lookBack } from "../core/past";
import { setPreferences, usePreferences } from "../core/preferences";
import { useIsPast, useProject } from "../core/project";
import { lines, type RecordFilter, takenBack, visitor, type Who } from "../core/record";
import { hover, pickMany, useSelection } from "../core/selection";
import type { Step } from "../generated/Step";
import { said, useT } from "../i18n";
import { RoundList } from "../insight/RoundList";
import { Button, Section } from "../parts";
import { Choose } from "../parts/Choose";
import { Icon } from "../parts/icons";
import { Prose } from "../parts/Prose";
import { LookDetails, StepDetails, Twist } from "./StepDetails";
import "./record.css";

/** Things as they are now, for names in a search that does not run again with every change. */
const names = () => useProject.getState().entities;

/** Rows drawn at first; a long case has thousands. */
const SHOWN = 300;
const EVERYTHING: RecordFilter = { who: "all", text: "", about: null };

type Shown = "steps" | "rounds";

/** Every step, or the searches with what changed between them; folded, only what happened last. */
export function RecordPanel() {
  const t = useT();
  const [chosen, setChosen] = useState<Shown>("steps");
  const [searching, setSearching] = useState(false);
  const last = useProject(s => s.steps.at(-1)?.step ?? 0);
  const past = useIsPast();
  // The past goes from step to step, whatever was on show before.
  const shown = past ? "steps" : chosen;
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
            onChange={v => setChosen(v as Shown)}
            isDisabled={past}
          >
            <Radio value="steps" className="segment segment-radio">
              {t("rounds.steps")}
            </Radio>
            <Radio value="rounds" className="segment segment-radio">
              {t("rounds.title")}
            </Radio>
          </RadioGroup>
          {shown === "steps" && last > 0 ? (
            <ToggleButton
              className="button quiet small"
              aria-label={t("record.search")}
              isSelected={searching}
              onChange={setSearching}
            >
              <Icon name="search" />
            </ToggleButton>
          ) : null}
          {last > 0 && !past ? (
            <Button
              look="quiet"
              small
              aria-label={t("past.open")}
              hint={t("past.openHint")}
              onPress={() => lookBack(last)}
            >
              <Icon name="past" />
            </Button>
          ) : null}
          {fold}
        </>
      }
    >
      {shown === "steps" ? <Steps searching={searching} /> : <RoundList />}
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

function Steps({ searching }: { searching: boolean }) {
  const t = useT();
  const steps = useProject(s => s.steps);
  const past = useProject(s => s.past);
  const words = useAi(s => s.said);
  const [who, setWho] = useState<Who>("all");
  const [text, setText] = useState("");
  const [things, setThings] = useState<readonly string[]>([]);
  const [most, setMost] = useState(SHOWN);
  const about = useAbout(things, steps.length);
  const list = useRef<HTMLOListElement>(null);
  // Whoever has scrolled up or opened something is reading, and what comes in does not take it away.
  const isBehind = useRef(false);
  const found = useMemo(
    () =>
      lines(
        steps,
        words,
        searching ? { who, text, about } : EVERYTHING,
        step => said(step.text),
        look => (look.refused ? looksSaid([look], names()) : lookSaid(look, names())),
      ),
    [steps, words, searching, who, text, about],
  );
  const back = useMemo(() => takenBack(steps, past ?? undefined), [steps, past]);
  const shown = found.slice(-most);
  const isLater = (after: number) => past !== null && past < steps.length && after >= past;
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow what is new
  useEffect(() => {
    if (!list.current || past !== null || isBehind.current) return;
    if (list.current.querySelector('[aria-expanded="true"]')) return;
    // Only this list, not the column it may be part of.
    list.current.scrollTop = list.current.scrollHeight;
  }, [found, past]);
  useEffect(() => {
    if (past === null) return;
    const row = list.current?.querySelector<HTMLElement>('[aria-current="step"]');
    if (!list.current || !row) return;
    list.current.scrollTop = row.offsetTop - list.current.offsetTop - list.current.clientHeight / 2;
  }, [past]);
  return (
    <>
      {searching ? (
        <div className="record-search">
          <input
            // biome-ignore lint/a11y/noAutofocus: the field appears because somebody asked for it
            autoFocus
            type="search"
            className="field"
            value={text}
            onChange={e => setText(e.target.value)}
            aria-label={t("record.searchText")}
            placeholder={t("record.searchText")}
          />
          <Choose
            label={t("record.who")}
            hideLabel
            value={who}
            options={[
              { key: "all", text: t("record.all") },
              { key: "human", text: t("record.human") },
              { key: "ai", text: t("record.byAi") },
              { key: "app", text: t("record.byApp") },
            ]}
            onChange={setWho}
          />
          <About things={things} choose={setThings} />
        </div>
      ) : null}
      {steps.length === 0 ? (
        <p className="empty soft">{t("record.none")}</p>
      ) : found.length === 0 ? (
        <p className="empty soft grow">{t("record.nothingFound")}</p>
      ) : (
        <ol
          className="scroll record"
          ref={list}
          onScroll={({ currentTarget: l }) => {
            isBehind.current = l.scrollHeight - l.scrollTop - l.clientHeight > 80;
          }}
        >
          {found.length > shown.length ? (
            <li className="record-more">
              <Button look="quiet" small onPress={() => setMost(most + 1000)}>
                {t("record.earlier", { n: found.length - shown.length })}
              </Button>
            </li>
          ) : null}
          {shown.map(({ step, words: spoken, looks, key, after }) =>
            step ? (
              <StepRow key={key} step={step} back={back.has(step.step)} past={past} />
            ) : looks ? (
              <LookRow key={key} looks={looks} later={isLater(after)} />
            ) : spoken ? (
              <SpokenRow key={spoken.key} words={spoken} later={isLater(after)} />
            ) : null,
          )}
        </ol>
      )}
    </>
  );
}

/** Steps about certain things, asked anew after each step; null: no such wish. */
function useAbout(things: readonly string[], steps: number): ReadonlySet<number> | null {
  const [about, setAbout] = useState<ReadonlySet<number> | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `steps` stands for new steps
  useEffect(() => {
    if (things.length === 0) {
      setAbout(null);
      return;
    }
    let current = true;
    void attempt(request<number[]>("journal.about", { ids: things })).then(list => {
      if (current && list) setAbout(new Set(list));
    });
    return () => {
      current = false;
    };
  }, [things, steps]);
  return about;
}

/** The wish to see only steps about what is selected. It stays with those things when something else is selected. */
function About({ things, choose }: { things: readonly string[]; choose: (things: readonly string[]) => void }) {
  const t = useT();
  const picked = useSelection(s => s.picked);
  const entities = useProject(s => s.entities);
  const name = (ids: readonly string[]) => {
    const names = ids.map(id => nameOf(entities.get(id), entities)).filter(n => n !== null);
    return names.length > 3 ? t("record.things", { n: ids.length }) : names.join(", ");
  };
  if (things.length > 0) {
    return (
      <Button small className="record-about" aria-label={t("record.anything")} onPress={() => choose([])}>
        {t("record.about", { what: name(things) || t("record.things", { n: things.length }) })}
        <Icon name="close" />
      </Button>
    );
  }
  const nameable = [...picked].filter(id => nameOf(entities.get(id), entities) !== null);
  return (
    <Button
      small
      look="quiet"
      className="record-about"
      isDisabled={nameable.length === 0}
      onPress={() => choose(nameable)}
    >
      {nameable.length > 0 ? t("record.about", { what: name(nameable) }) : t("record.pickFirst")}
    </Button>
  );
}

function SpokenRow({ words, later }: { words: Said; later: boolean }) {
  const t = useT();
  return (
    <li className="spoken" data-by={words.by} data-later={later || undefined}>
      {words.by === "user" ? <strong>{t("ai.you")}: </strong> : null}
      {words.by === "ai" ? <Prose text={words.text} /> : words.text}
    </li>
  );
}

/** Something the AI only looked at, or could not change: quiet, and opened by whoever wants to know. */
function LookRow({ looks, later }: { looks: readonly Look[]; later: boolean }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const [open, setOpen] = useState(false);
  const text = looksSaid(looks, entities);
  return (
    <li className="look" data-later={later || undefined}>
      <div className="look-head">
        <Twist open={open} toggle={() => setOpen(!open)} label={t("detail.open")} />
        <button type="button" className="look-text" tabIndex={-1} onClick={() => setOpen(!open)}>
          {text}
        </button>
      </div>
      {open ? <LookDetails looks={looks} /> : null}
    </li>
  );
}

function StepRow({ step, back, past }: { step: Step; back: boolean; past: number | null }) {
  const t = useT();
  const outside = visitor(step.actor);
  const who = outside ? t("outside.who", { name: outside }) : step.actor.who === "ai" ? t("record.ai") : null;
  const [open, setOpen] = useState(false);
  return (
    <li
      className="step"
      data-open={open || undefined}
      data-who={step.actor.who}
      data-undone={back || undefined}
      data-later={(past !== null && step.step > past) || undefined}
      aria-current={past === step.step ? "step" : undefined}
    >
      <Twist open={open} toggle={() => setOpen(!open)} label={t("detail.open")} />
      <button
        type="button"
        className="step-main"
        onClick={() => (past === null ? pickMany(step.about) : lookBack(step.step))}
        onPointerEnter={() => hover(step.about[0] ?? null)}
        onPointerLeave={() => hover(null)}
      >
        {who ? <span className="step-who">{who}</span> : null}
        <span>{said(step.text)}</span>
        {step.why ? <span className="step-why soft">{step.why}</span> : null}
      </button>
      {past === null ? (
        <span className="step-back">
          <Button
            look="quiet"
            small
            aria-label={t("record.look")}
            hint={t("record.look")}
            onPress={() => lookBack(step.step)}
          >
            <Icon name="past" />
          </Button>
          {step.kind.kind === "do" && !back && step.actor.who !== "app" ? (
            <Button
              look="quiet"
              small
              aria-label={t("record.withdraw")}
              hint={t("record.withdraw")}
              onPress={() => void attempt(request("withdraw", { step: step.step }))}
            >
              <Icon name="undo" />
            </Button>
          ) : null}
        </span>
      ) : null}
      {open ? <StepDetails step={step} /> : null}
    </li>
  );
}
