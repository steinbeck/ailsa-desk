/** What is left: the number of structures after every step, always with its unit and never looking more certain than it is. */
import { useProject } from "../core/project";
import type { LiveState } from "../generated/LiveState";
import { type Key, useT } from "../i18n";
import { Section } from "../parts";

type Tone = "plain" | "attention" | "alarm";

function headline(state: LiveState | null): { key: Key; values?: Record<string, number>; tone: Tone; more?: Key } {
  if (!state || state.is === "idle") return { key: "remains.idle", tone: "plain" };
  if (state.is === "searching") return { key: "remains.searching", tone: "plain" };
  const n = state.structures;
  const s = Math.round(state.seconds);
  switch (state.outcome) {
    case "solutions":
      return n === 1
        ? { key: "remains.structures", values: { n }, tone: "plain", more: "remains.single" }
        : { key: "remains.structures", values: { n }, tone: "plain" };
    case "no_solution":
      return { key: "remains.none", tone: "alarm", more: "remains.noneText" };
    case "time_limit":
      return n > 0
        ? { key: "remains.time", values: { n, s }, tone: "attention" }
        : { key: "remains.timeNone", values: { s }, tone: "attention" };
    case "solution_limit":
      return { key: "remains.limit", values: { n }, tone: "attention" };
    case "combination_limit":
      return { key: "remains.combinations", values: { n }, tone: "attention" };
    case "refused":
      return { key: "remains.refused", tone: "alarm" };
    case "not_run":
      return { key: "remains.notRun", tone: "alarm" };
    case "cancelled":
      return { key: "remains.searching", tone: "plain" };
    case "failed":
      return { key: "remains.failed", tone: "alarm" };
  }
}

export function RemainsPanel() {
  const t = useT();
  const state = useProject(s => s.live?.state ?? null);
  const { key, values, tone, more } = headline(state);
  return (
    <Section title={t("remains.title")} grow={3}>
      <div className="remains" aria-live="polite">
        <p className={`remains-number ${tone === "plain" ? "" : tone}`}>{t(key, values)}</p>
        {state?.is === "done" && state.outcome === "solutions" && state.assignments > state.structures ? (
          <p className="small soft">{t("remains.assignments", { n: state.assignments })}</p>
        ) : null}
        {more ? <p className="small">{t(more)}</p> : null}
        {state?.is === "done" && state.message ? <p className="small soft selectable">{state.message}</p> : null}
      </div>
    </Section>
  );
}
