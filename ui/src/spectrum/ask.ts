/** A small question at a place of a spectrum: what should this signal be called, where should it lie, does its correlation hold? */
import { create } from "zustand";

export interface Ask {
  kind: "reference" | "assign" | "judge";
  spectrum: string;
  /** Peak or integral, if it is about one. */
  signal?: string;
  /** Position in axis units, slowest dimension first. */
  at: readonly number[];
  /** Place in the plot in pixels, to open next to. */
  x: number;
  y: number;
}

export const useAsk = create<{ ask: Ask | null }>(() => ({ ask: null }));

/** The signal whose atom is wanted. A click on an atom closes the question before it arrives, so this lives a little longer. */
let waiting: string | null = null;

export function askHere(ask: Ask): void {
  waiting = ask.kind === "assign" && ask.at.length === 1 ? (ask.signal ?? null) : null;
  useAsk.setState({ ask });
}

export function askNothing(): void {
  const signal = waiting;
  setTimeout(() => {
    if (waiting === signal && useAsk.getState().ask === null) waiting = null;
  }, 400);
  useAsk.setState({ ask: null });
}

/** The signal a chosen atom is the answer for, asked once. */
export function takeWaiting(): string | null {
  const signal = waiting;
  waiting = null;
  return signal;
}
