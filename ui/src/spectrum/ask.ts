/** A small question at a place of a spectrum: what should this signal be called, where should it lie? */
import { create } from "zustand";

export interface Ask {
  kind: "reference";
  spectrum: string;
  /** Position in axis units, slowest dimension first. */
  at: readonly number[];
  /** Place in the plot in pixels, to open next to. */
  x: number;
  y: number;
}

export const useAsk = create<{ ask: Ask | null }>(() => ({ ask: null }));

export const askHere = (ask: Ask): void => useAsk.setState({ ask });
export const askNothing = (): void => useAsk.setState({ ask: null });
