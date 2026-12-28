/** Texts of the interface. Every entry has both languages; the compiler complains if one is missing. */
import { create } from "zustand";
import type { Text } from "../generated/Text";
import { texts } from "./texts";

export type Language = "en" | "de";
export type Key = keyof typeof texts;

export function systemLanguage(): Language {
  return navigator.language.toLowerCase().startsWith("de") ? "de" : "en";
}

export const useLanguage = create<{ language: Language }>(() => ({ language: systemLanguage() }));

/** Shows everything in a language; null: that of the system. The choice itself is kept in the settings. */
export function applyLanguage(chosen: Language | null): void {
  const language = chosen ?? systemLanguage();
  document.documentElement.lang = language;
  useLanguage.setState({ language });
}

document.documentElement.lang = useLanguage.getState().language;

/** A number with a decimal point and narrow spaces between thousands: a German full stop would look like a decimal point. */
export function count(value: number): string {
  return value.toLocaleString("en").replaceAll(",", "\u202f");
}

/** Chooses the words that go with the number before them: `1 ⟨structure fits|structures fit⟩`. As `agree` in the core. */
export function agree(text: string): string {
  return text.replace(
    /(?<![\d.,\u202f])([\d.,\u202f]*\d) ⟨([^⟨|⟩]*)\|([^⟨|⟩]*)⟩/g,
    (_, n: string, one: string, more: string) => `${n} ${n === "1" ? one : more}`,
  );
}

function fill(text: string, values: Record<string, string | number> | undefined): string {
  if (!values) return text;
  return agree(
    text.replace(/\{(\w+)\}/g, (whole, name: string) => {
      const value = values[name];
      return value === undefined ? whole : typeof value === "number" ? count(value) : value;
    }),
  );
}

export function language(): Language {
  return useLanguage.getState().language;
}

/** The text for a key; `{name}` is replaced by the value given. Entries with `one` choose by the value `n`. */
export function tr(key: Key, values?: Record<string, string | number>): string {
  const entry: { en: string; de: string; one?: { en: string; de: string } } = texts[key];
  const chosen = entry.one && values?.["n"] === 1 ? entry.one : entry;
  return fill(chosen[language()], values);
}

/** For components: renders again when the language changes. */
export function useT(): typeof tr {
  useLanguage(s => s.language);
  return tr;
}

/** A sentence written by the core. */
export function said(text: Text): string {
  return text[language()];
}

/**
 * A shift as people write it: two digits, decimal point in both languages, as in the literature. A five goes up, whatever its
 * binary form, as in the core: 1.085 is 1.09.
 */
export function ppm(value: number, digits = 2): string {
  return (value + (value < 0 ? -1e-7 : 1e-7)).toFixed(digits);
}
