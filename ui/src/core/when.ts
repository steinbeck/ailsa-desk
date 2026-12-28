/** Moments said as people say them: the day as far as it is needed, then the time. */
import { language, tr } from "../i18n";

const locale = () => (language() === "de" ? "de-DE" : "en-GB");
export const clock = (at: Date): string => at.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });

/** Days between two moments as the calendar counts them, also over a change of the clocks. */
function daysBetween(now: Date, at: Date): number {
  const midnight = (d: Date) => Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  return Math.round((midnight(at) - midnight(now)) / 86_400_000);
}

/** `today at 19:26`, `tomorrow at 09:00`, `on Thursday 31 December at 19:26`. */
export function whenSaid(at: Date, now: Date = new Date()): string {
  const time = clock(at);
  const days = daysBetween(now, at);
  if (days === 0) return tr("when.today", { time });
  if (days === 1) return tr("when.tomorrow", { time });
  const day = at.toLocaleDateString(locale(), {
    weekday: "long",
    day: "numeric",
    month: "long",
    // Beyond a few months the weekday alone no longer tells the year.
    ...(Math.abs(days) > 180 ? { year: "numeric" } : {}),
  });
  return tr("when.day", { day, time });
}

/** What to say about a quota that is used up: when there is some again, and that the run can go on then. */
export function quotaSaid(resetsAt: string | null, now: Date = new Date()): string {
  const at = resetsAt ? new Date(resetsAt) : null;
  if (!at || Number.isNaN(at.getTime())) return tr("ai.quotaUnknown");
  return at <= now ? tr("ai.quotaBack") : tr("ai.quotaResets", { when: whenSaid(at, now) });
}
