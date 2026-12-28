/** What opens below a line of the record: settings, changes, and the exchange with the AI word by word. */
import { useEffect, useRef, useState } from "react";
import { explained } from "../ai/AiBar";
import { type Look, lookSaid } from "../ai/looks";
import { request } from "../core/client";
import { type Changes, changesOf, type Fact, type Group, settingsOf } from "../core/details";
import { goToPlace, placeOf } from "../core/gaze";
import { howMany } from "../core/names";
import { useProject } from "../core/project";
import { visitor } from "../core/record";
import { openDialog } from "../core/stage";
import { whenSaid } from "../core/when";
import type { Called } from "../generated/Called";
import type { Entry } from "../generated/Entry";
import type { Step } from "../generated/Step";
import { useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import "./details.css";

/** Something the core knows; undefined while it is on its way, null if there is none. */
function useAsked<T>(method: string, params: Record<string, unknown> | null): T | null | undefined {
  const [answer, setAnswer] = useState<{ key: string; value: T | null }>();
  const key = params ? JSON.stringify([method, params]) : "";
  useEffect(() => {
    if (!key) return;
    let current = true;
    const [name, wanted] = JSON.parse(key) as [string, Record<string, unknown>];
    request<T | null>(name, wanted).then(
      value => current && setAnswer({ key, value }),
      () => current && setAnswer({ key, value: null }),
    );
    return () => {
      current = false;
    };
  }, [key]);
  return key ? (answer?.key === key ? answer.value : undefined) : null;
}

/** Scrolls the list so far that what was opened is to be seen, but never its own line out of sight. */
function useInSight<T extends HTMLElement>(ready: boolean, more = false) {
  const ref = useRef<T>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `more` stands for something opened inside
  useEffect(() => {
    const row = ref.current?.closest("li.step, li.look");
    const list = row?.closest<HTMLElement>(".record");
    if (!ready || !row || !list) return;
    const [r, l] = [row.getBoundingClientRect(), list.getBoundingClientRect()];
    const below = r.bottom - l.bottom;
    if (below > 0) list.scrollTop += Math.min(below, r.top - l.top);
  }, [ready, more]);
  return ref;
}

/** The mark that opens and closes something. */
export function Twist({ open, toggle, label }: { open: boolean; toggle: () => void; label: string }) {
  return (
    <button type="button" className="twist" aria-expanded={open} aria-label={label} title={label} onClick={toggle}>
      <Icon name={open ? "down" : "later"} />
    </button>
  );
}

/** Names of a list in one line. More than these are only counted. */
const NAMED = 12;
/** Changed things, each with a line of its own. */
const LISTED = 6;

export function StepDetails({ step }: { step: Step }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const entry = useAsked<Entry>("journal.entry", { step: step.step });
  const { actor } = step;
  const inside = actor.who === "ai" && !visitor(actor);
  const [exact, setExact] = useState(false);
  const called = useAsked<Called>("ai.call", inside && exact ? { run: actor.run, step: step.step } : null);
  const box = useInSight<HTMLDivElement>(!!entry && called !== undefined, exact);
  if (!entry) return null;
  const run = entry.changes.map(c => c.after).find(e => e?.type === "ai_run");
  // What the app itself writes down has no settings anybody chose.
  const args = entry.command.cmd === "app.record" ? {} : ((entry.command as { args?: object }).args ?? {});
  // For a run that begins or goes on it is the model and the service that count.
  const chosen = run ? { model: run.model, effort: run.effort, provider: run.provider, strategy: run.strategy } : args;
  const facts = settingsOf(chosen as Record<string, unknown>, entities);
  const about: Fact[] = [
    { field: "at", name: t("detail.at"), value: whenSaid(new Date(entry.at)) },
    ...(actor.who === "ai" ? [{ field: "by", name: t("detail.by"), value: actor.model }] : []),
  ];
  const state = run ? explained(run) : null;
  return (
    <div className="details small" ref={box}>
      <Facts facts={[...facts, ...about]} />
      <Made changes={changesOf(entry.changes, entities)} />
      {state ? <p>{state}</p> : null}
      {run ? (
        <Button small onPress={() => openDialog("instructions", run.id)}>
          {t("ai.instructionsOpen")}
        </Button>
      ) : null}
      {inside ? (
        <div className="look-head">
          <Twist open={exact} toggle={() => setExact(!exact)} label={t("detail.verbatim")} />
          <button type="button" className="look-text" tabIndex={-1} onClick={() => setExact(!exact)}>
            {t("detail.verbatim")}
          </button>
        </div>
      ) : null}
      {exact && called ? <Exchange called={called} /> : null}
      {exact && called === null ? <p className="soft">{t("detail.notKept")}</p> : null}
    </div>
  );
}

function Facts({ facts }: { facts: readonly Fact[] }) {
  if (facts.length === 0) return null;
  return (
    <dl className="detail-facts">
      {facts.map(f => (
        <div key={f.field}>
          <dt>{f.name}</dt>
          <dd>{f.value}</dd>
        </div>
      ))}
    </dl>
  );
}

function Made({ changes: { made, removed, changed } }: { changes: Changes }) {
  const t = useT();
  const groups = (list: readonly Group[], key: "detail.made" | "detail.removed") =>
    list.map(({ type, n, names }) => (
      <p key={`${key} ${type}`}>
        <b>{t(key, { what: howMany(type, n) })}</b>
        {names.length > 0 ? ` – ${names.slice(0, NAMED).join(", ")}` : ""}
        {names.length > NAMED ? ` ${t("detail.more", { n: names.length - NAMED })}` : ""}
      </p>
    ));
  // A thing of which only the reason changed has nothing to tell here.
  const told = changed.filter(c => c.facts.length > 0);
  return (
    <>
      {groups(made, "detail.made")}
      {groups(removed, "detail.removed")}
      {told.length > 0 ? (
        <div>
          <b>{t("detail.changed")}</b>
          <ul>
            {told.slice(0, LISTED).map(c => (
              <li key={c.id}>
                {c.name}: {c.facts.map(f => (f.value ? `${f.name} ${f.value}` : f.name)).join("; ")}
              </li>
            ))}
            {told.length > LISTED ? <li>{t("detail.more", { n: told.length - LISTED })}</li> : null}
          </ul>
        </div>
      ) : null}
    </>
  );
}

/** Word by word, for whoever wants to know exactly. */
function Exchange({ called }: { called: Called }) {
  const t = useT();
  const { input, answer, pictures } = called;
  const sent = Object.keys((input as object | null) ?? {}).length > 0 ? ` ${JSON.stringify(input, null, 1)}` : "";
  const [first] = pictures;
  return (
    <div className="exchange">
      <h3>{t("detail.asked")}</h3>
      <Exact label={t("detail.asked")} text={`${called.tool}${sent}`} />
      <h3>{t("detail.answered")}</h3>
      {answer === null ? <p className="soft">{t("detail.noAnswer")}</p> : null}
      {answer ? <Exact label={t("detail.answered")} text={answer} /> : null}
      {first ? (
        <p className="soft">{t("detail.pictures", { n: pictures.length, size: `${first.width} × ${first.height}` })}</p>
      ) : null}
    </div>
  );
}

function Exact({ label, text }: { label: string; text: string }) {
  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: a long text is scrolled with the keyboard
    <section className="exact selectable" tabIndex={0} aria-label={label}>
      <pre>{text}</pre>
    </section>
  );
}

/** Everything that was looked at between two steps; one look opens at once, several one by one. */
export function LookDetails({ looks }: { looks: readonly Look[] }) {
  return (
    <ul className="looks small">
      {looks.map(look => (
        <OneLook key={look.call} look={look} alone={looks.length === 1} />
      ))}
    </ul>
  );
}

function OneLook({ look, alone }: { look: Look; alone: boolean }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const [open, setOpen] = useState(alone);
  const called = useAsked<Called>("ai.call", open ? { run: look.run, call: look.call } : null);
  const box = useInSight<HTMLLIElement>(open && called !== undefined);
  const what = lookSaid(look, entities);
  const place = placeOf(look.tool, look.input, entities);
  return (
    <li ref={box}>
      <div className="look-line">
        {alone ? null : <Twist open={open} toggle={() => setOpen(!open)} label={`${t("detail.open")}: ${what}`} />}
        <span>{look.refused ? null : what}</span>
        {place ? (
          <Button small look="quiet" aria-label={t("look.showWhat", { what })} onPress={() => goToPlace(place)}>
            {t("look.show")}
          </Button>
        ) : null}
      </div>
      {open && called ? <Exchange called={called} /> : null}
      {open && called === null ? <p className="soft">{t("detail.notKept")}</p> : null}
    </li>
  );
}
