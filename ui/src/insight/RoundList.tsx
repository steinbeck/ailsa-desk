/** One search after another: what was added or taken away before it, what that did, and the way back to it. */
import { useEffect, useRef, useState } from "react";
import { act } from "../core/actionList";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { useProject } from "../core/project";
import { remaining } from "../core/remaining";
import { hover, pick } from "../core/selection";
import type { Round } from "../generated/Round";
import type { Shift } from "../generated/Shift";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { RunGoing } from "./Going";
import { useFollowRounds, useRounds } from "./rounds";
import "./insight.css";

/** More changes than this are folded. */
const SHOWN = 4;
const SIGN = { added: "+", removed: "−", changed: "±" } as const;

export function RoundList() {
  const t = useT();
  useFollowRounds();
  const rounds = useRounds(s => s.list);
  const list = useRef<HTMLOListElement>(null);
  // The search the present entries belong to; after a change of theirs, the last one.
  const shown = rounds.findLast(r => r.current)?.run ?? rounds.at(-1)?.run;
  // biome-ignore lint/correctness/useExhaustiveDependencies: follow what is new
  useEffect(() => {
    const item = [...(list.current?.children ?? [])].find(e => (e as HTMLElement).dataset.run === shown);
    // Only this list, not the column it may be part of.
    if (list.current && item)
      list.current.scrollTop += item.getBoundingClientRect().top - list.current.getBoundingClientRect().top;
  }, [shown, rounds.length]);
  const searching = useProject(s => [...s.jobs.values()].some(j => j.kind === "search"));
  return (
    <>
      {rounds.length === 0 ? (
        <p className="empty soft">{t("rounds.none")}</p>
      ) : (
        <ol className="scroll rounds" ref={list}>
          {rounds.map(round => (
            <Item key={round.run} round={round} first={round === rounds[0]} />
          ))}
        </ol>
      )}
      <div className="rounds-end">
        <Button
          small
          isDisabled={searching || rounds.some(r => r.current && r.long_range === 0)}
          onPress={() => act("search.start")}
        >
          {t(searching ? "remains.searching" : "rounds.record")}
        </Button>
      </div>
    </>
  );
}

const pickOutcome = ({ outcome, structures, seconds }: Round) => ({ outcome, structures, seconds });

function Item({ round, first }: { round: Round; first: boolean }) {
  const t = useT();
  const { gone, first_stays: stays } = round;
  const running = round.state === "running";
  // The words of the headline: every way a search can end has its own there.
  const { key, values, tone } = remaining(
    running ? null : { is: "done", assignments: 0, message: null, ...pickOutcome(round) },
  );
  const time = new Date(round.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return (
    <li className="round" data-run={round.run} data-current={round.current || undefined}>
      <p className="round-head">
        <strong className={tone === "plain" ? "" : tone}>{running ? t("remains.searching") : t(key, values)}</strong>
        <span className="small soft">
          {round.actor.who === "ai" ? `${t("record.ai")} ` : ""}
          {time}
        </span>
      </p>
      {running ? <RunGoing run={round.run} /> : null}
      <Changes list={round.changes} shown={first ? 0 : SHOWN} />
      {gone !== null && round.new !== null ? (
        <p className="small">
          {gone > 0 ? `${t("rounds.gone", { n: gone })} ` : ""}
          {round.new > 0 ? t("rounds.new", { n: round.new }) : ""}
          {gone === 0 && round.new === 0 ? t("rounds.nothing") : ""}
          {stays !== null ? ` ${t(stays ? "rounds.stays" : "rounds.other")}` : ""}
        </p>
      ) : null}
      <p className="round-end small soft">
        <span>{t(round.current ? "rounds.current" : "rounds.earlier")}</span>
        {round.current || running ? null : (
          <Button look="quiet" small onPress={() => void attempt(run("rounds.restore", { run: round.run }))}>
            {t("rounds.restore")}
          </Button>
        )}
      </p>
    </li>
  );
}

/** Everything is new in the first search, so its entries are only counted. */
function Changes({ list, shown: most }: { list: readonly Shift[]; shown: number }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const entities = useProject(s => s.entities);
  // One more is not worth a button of its own.
  const shown = open || (most > 0 && list.length <= most + 1) ? list : list.slice(0, most);
  if (list.length === 0) return <p className="small soft">{t("rounds.same")}</p>;
  return (
    <ul className="shifts small">
      {shown.map(shift => {
        const { id } = shift;
        const there = id !== null && entities.has(id) && id !== "sample";
        return (
          <li key={`${id} ${shift.text.en}`} data-how={shift.how}>
            <span className="shift-sign" aria-hidden="true">
              {SIGN[shift.how]}
            </span>
            <span className="visually-hidden">{t(`rounds.${shift.how}`)}</span>
            {there ? (
              <button
                type="button"
                className="plain-link"
                onClick={() => pick(id)}
                onPointerEnter={() => hover(id)}
                onPointerLeave={() => hover(null)}
              >
                {said(shift.text)}
              </button>
            ) : (
              said(shift.text)
            )}
          </li>
        );
      })}
      {list.length > shown.length || open ? (
        <li>
          <Button look="quiet" small aria-expanded={open} onPress={() => setOpen(!open)}>
            {open
              ? t("rounds.fold")
              : t(most > 0 ? "rounds.more" : "rounds.entries", { n: list.length - shown.length })}
          </Button>
        </li>
      ) : null}
    </ul>
  );
}
