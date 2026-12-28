/**
 * What people set for the app as a whole. The core keeps it in one file (`settings.get`, `settings.set`); this is the copy
 * the interface reads. Never put secrets here: the core refuses fields it does not know.
 */
import { create } from "zustand";
import type { Settings } from "../generated/Settings";
import { applyLanguage } from "../i18n";
import { request } from "./client";
import { attempt } from "./notice";
import { shell } from "./transport";

export type Patch<T> = {
  [K in keyof T]?: (T[K] extends readonly unknown[] ? T[K] : T[K] extends object ? Patch<T[K]> : T[K]) | null;
};

/** Only until the core has answered, which takes a few milliseconds; the real values are in `crates/desk-app/src/settings.rs`. */
const FIRST: Settings = {
  language: null,
  appearance: "system",
  spectra_appearance: "same",
  live: { on: true, seconds: 8, solutions: 3000 },
  search: { seconds: 60, solutions: 20000, combinations: 24 },
  wheel: "level",
  letter_keys: true,
  keys: {},
  updates: { check: null },
  layout: { left: 240, right: 272, left_open: true, right_open: true, record_open: true },
  tour: { step: null, left: false, finished: false },
  ai: { services: {}, usual: "claude_code", visitors: false, limits: { usd: 5, tokens: null } },
};

export const usePreferences = create<Settings>(() => FIRST);

/** The settings as the core has them now. */
export function takePreferences(settings: Settings): void {
  usePreferences.setState(settings, true);
  applyLanguage(settings.language);
  if (settings.appearance === "system") delete document.documentElement.dataset["appearance"];
  else document.documentElement.dataset["appearance"] = settings.appearance;
  shell.setAppearance?.(settings.appearance);
}

export async function loadPreferences(): Promise<void> {
  takePreferences(await request<Settings>("settings.get"));
}

/** Changes only the fields named; `null` returns a field to its usual value. */
export async function setPreferences(patch: Patch<Settings>): Promise<void> {
  const settings = await attempt(request<Settings>("settings.set", patch));
  if (settings) takePreferences(settings);
}
