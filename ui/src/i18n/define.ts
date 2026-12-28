/** One text in both languages; `one` is for the number 1. */
export interface Entry {
  en: string;
  de: string;
  one?: { en: string; de: string };
}

/** Keeps the names of the entries, so that a misspelt key is an error. */
export const define = <K extends string>(entries: Record<K, Entry>): Record<K, Entry> => entries;
