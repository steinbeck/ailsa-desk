/**
 * Who asks the person something at this moment. Never are two questions open at once: the one that came first keeps its place
 * until it is answered, the others wait for it. The next step the guide suggests is no question of this kind and gives way to all
 * of them. Every place where something waits for a person is listed in `docs/dev/questions.md`.
 */
import { useEffect } from "react";
import { create } from "zustand";

/** `start`: the window that starts an AI. The person opened it, but it asks for an agreement, so nobody else may meanwhile. */
export type Asker = "ai" | "formula" | "visitor" | "start";

/** The order after one begins to want an answer, or no longer does. */
export function arranged(queue: readonly Asker[], who: Asker, wants: boolean): readonly Asker[] {
  if (wants === queue.includes(who)) return queue;
  return wants ? [...queue, who] : queue.filter(q => q !== who);
}

const useQueue = create<{ queue: readonly Asker[] }>(() => ({ queue: [] }));

const arrange = (who: Asker, wants: boolean) =>
  useQueue.setState(({ queue }) => ({ queue: arranged(queue, who, wants) }));

/** True if this one may put its question now. Used once for each. */
export function useTurn(who: Asker, wants: boolean): boolean {
  useEffect(() => {
    arrange(who, wants);
  }, [who, wants]);
  useEffect(() => () => arrange(who, false), [who]);
  return useQueue(s => s.queue[0] === who) && wants;
}

/** Who has the turn. */
export const useFirst = (): Asker | null => useQueue(s => s.queue[0] ?? null);

/** True while somebody waits for an answer. */
export const useIsAsked = (): boolean => useQueue(s => s.queue.length > 0);
