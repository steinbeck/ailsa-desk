/** What is asked of the record of steps: which ones were taken back, and which ones somebody is looking for. */
import type { Actor } from "../generated/Actor";
import type { Step } from "../generated/Step";
import type { Said } from "./ai";

/** Steps no longer in force after step `upTo`: undone or taken back, and not redone since. */
export function takenBack(steps: readonly Step[], upTo = Number.POSITIVE_INFINITY): ReadonlySet<number> {
  const out = new Set<number>();
  const kinds = new Map(steps.map(s => [s.step, s.kind]));
  const take = (of: number, back: boolean) => {
    if (back) out.add(of);
    else out.delete(of);
    // A withdrawal that is undone brings the step back that it had taken away.
    const kind = kinds.get(of);
    if (kind?.kind === "withdraw") take(kind.of, !back);
  };
  for (const { step, kind } of steps) {
    if (step > upTo) break;
    if (kind.kind !== "do") take(kind.of, kind.kind !== "redo");
  }
  return out;
}

/** Name of a program from outside; null for everybody else. See `crates/desk-app/src/ai/visitors.rs`. */
export function visitor(actor: Actor): string | null {
  return actor.who === "ai" && actor.run.startsWith("mcp:") ? actor.run.slice(4) : null;
}

export type Who = "all" | "human" | "ai" | "app";

export interface RecordFilter {
  who: Who;
  text: string;
  /** Only these steps, because they are about something in particular. */
  about: ReadonlySet<number> | null;
}

export interface Line {
  step: Step | null;
  words: Said | null;
}

/** Without capitals and accents: `grosse` finds `Größe`. */
const flat = (text: string) => text.toLocaleLowerCase().normalize("NFKD").replace(/\p{M}/gu, "").replaceAll("ß", "ss");

/** Steps and words in one order, as far as they match. Every word of the search has to occur. */
export function lines(
  steps: readonly Step[],
  words: readonly Said[],
  { who, text, about }: RecordFilter,
  textOf: (step: Step) => string,
): Line[] {
  const wanted = flat(text).split(/\s+/).filter(Boolean);
  const matches = (content: string) => {
    if (wanted.length === 0) return true;
    const plain = flat(content);
    return wanted.every(w => plain.includes(w));
  };
  const said = words
    // What was said is about the case as a whole, and nobody can tell which atom was meant.
    .filter(w => !about && (who === "all" || who === (w.by === "user" ? "human" : w.by)) && matches(w.text))
    .map(w => ({ at: w.after + 0.5, line: { step: null, words: w } }));
  const done = steps
    .filter(s => (who === "all" || s.actor.who === who) && (!about || about.has(s.step)))
    .filter(s => matches(`${s.step} ${textOf(s)} ${s.why ?? ""}`))
    .map(s => ({ at: s.step, line: { step: s, words: null } }));
  // Both are in order already; a stable sort keeps words said at the same place in theirs.
  return [...done, ...said].sort((a, b) => a.at - b.at).map(x => x.line);
}
