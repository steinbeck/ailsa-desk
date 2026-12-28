/** What the core knows about the conditions: their names at once, what each of them carries as soon as it is counted. */
import { useEffect, useState } from "react";
import { create } from "zustand";
import { request } from "../core/client";
import { useProject } from "../core/project";
import type { Command } from "../generated/Command";
import type { Conditions } from "../generated/Conditions";
import type { Effect } from "../generated/Effect";
import type { Named } from "../generated/Named";
import type { SearchSettings } from "../generated/SearchSettings";
import type { Together } from "../generated/Together";
import { type Key, useT } from "../i18n";
import { type Drawn, NOTHING } from "../molecule/edits";

interface ConditionsState {
  names: readonly Named[];
  settings: SearchSettings | null;
  now: Effect | null;
  /** What would be left without each of them. */
  without: ReadonlyMap<string, Effect>;
  /** For bonds: what would be left if what was settled along with them were open again as well. */
  together: ReadonlyMap<string, Together>;
  counting: boolean;
}

export const useConditions = create<ConditionsState>(() => ({
  names: [],
  settings: null,
  now: null,
  without: new Map(),
  together: new Map(),
  counting: false,
}));

/** The fragment somebody is working on. It outlives the window: Esc must not throw a drawing away. */
interface Draft {
  drawing: Drawn;
  name: string;
  mode: "required" | "forbidden";
  why: string;
  /** The fragment of the project that is being changed. */
  of: string | null;
}
export const NO_DRAFT: Draft = { drawing: NOTHING, name: "", mode: "required", why: "", of: null };
export const useDraft = create<Draft>(() => NO_DRAFT);

/** Names and settings follow every step. Used once, in the frame. */
export function useFollowConditions(): void {
  const step = useProject(s => s.steps.length);
  const opened = useProject(s => s.opened);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` and `opened` stand for everything entered
  useEffect(() => {
    let current = true;
    void Promise.all([request<Named[]>("conditions.list"), request<SearchSettings>("search.settings")]).then(
      ([names, settings]) => {
        if (current) useConditions.setState({ names, settings });
      },
      () => {},
    );
    return () => {
      current = false;
    };
  }, [step, opened]);
}

/** In another project the atoms of a draft would be others. */
useProject.subscribe((now, before) => {
  if (now.opened !== before.opened) useDraft.setState(NO_DRAFT);
});

/** Counts what each condition carries, while somebody looks at them. Every one needs a search of its own. */
export function useCounting(): void {
  const step = useProject(s => s.steps.length);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` stands for everything entered
  useEffect(() => {
    let current = true;
    useConditions.setState({ counting: true });
    const wait = window.setTimeout(() => {
      request<Conditions>("conditions").then(
        ({ now, items }) => {
          if (current) {
            useConditions.setState({
              now,
              without: new Map(items.map(i => [i.id, i.without])),
              together: new Map(items.flatMap(i => (i.together ? [[i.id, i.together] as const] : []))),
              counting: false,
            });
          }
        },
        () => {
          if (current) useConditions.setState({ now: null, without: new Map(), together: new Map(), counting: false });
        },
      );
    }, 150);
    return () => {
      current = false;
      window.clearTimeout(wait);
    };
  }, [step]);
}

/** What a command would leave, asked a moment after it stops changing. */
export function useTrial(command: Command | null): Effect | null {
  const key = command ? JSON.stringify(command) : "";
  const step = useProject(s => s.steps.length);
  const [found, setFound] = useState<{ key: string; effect: Effect } | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` stands for everything entered
  useEffect(() => {
    if (!key) return;
    let current = true;
    const wait = window.setTimeout(() => {
      request<Effect>("conditions.try", { command: JSON.parse(key) }).then(
        effect => {
          if (current) setFound({ key, effect });
        },
        () => {
          if (current) setFound(null);
        },
      );
    }, 250);
    return () => {
      current = false;
      window.clearTimeout(wait);
    };
  }, [key, step]);
  return found && found.key === key ? found.effect : null;
}

/** One of three sentences: a number, a number that is not all, none. */
export function useWords(): (effect: Effect, words: { some: Key; more: Key; none: Key }) => string {
  const t = useT();
  return (effect, { some, more, none }) => {
    const n = effect.structures;
    // The engine gave up before it found anything: that is no number.
    if (!effect.complete && n === 0) return t("conditions.stuck");
    if (!effect.complete) return t(more, { n });
    return n === 0 ? t(none) : t(some, { n });
  };
}
