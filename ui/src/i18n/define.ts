export interface Entry {
  en: string;
  de: string;
  /** Used if the value `n` is 1. */
  one?: { en: string; de: string };
}

/** Both languages are required by the type; `npm run check` looks at the content as well. */
export const define = <K extends string>(entries: Record<K, Entry>): Record<K, Entry> => entries;
