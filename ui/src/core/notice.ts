/** One line at the top that says what did not work and why. It stays until something else happens or it is dismissed. */
import { create } from "zustand";
import { said } from "../i18n";
import { Refused } from "./client";

/** `news`: nothing went wrong. */
export const useNotice = create<{ text: string | null; news?: boolean }>(() => ({ text: null }));

/** Says something that is not a problem, in the same place. */
export function tell(text: string): void {
  useNotice.setState({ text, news: true });
}

/** Says that something did not work, for reasons the core does not know. */
export function complain(text: string): void {
  useNotice.setState({ text, news: false });
}

/** Runs something the user asked for and shows the reason if the core refuses. */
export async function attempt<T>(work: Promise<T>): Promise<T | null> {
  try {
    const result = await work;
    useNotice.setState({ text: null });
    return result;
  } catch (error) {
    useNotice.setState({ news: false, text: error instanceof Refused ? said(error.text) : String(error) });
    return null;
  }
}

export function dismiss(): void {
  useNotice.setState({ text: null });
}
