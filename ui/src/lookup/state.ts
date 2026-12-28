/** What the window for known compounds knows. Kept while the app runs, so that closing the window loses nothing. */
import { create } from "zustand";
import { onEvent, Refused, request } from "../core/client";
import type { Candidate } from "../generated/Candidate";
import type { LookupAnswer } from "../generated/LookupAnswer";
import type { LookupDrawing } from "../generated/LookupDrawing";
import type { LookupHit } from "../generated/LookupHit";
import type { LookupReading } from "../generated/LookupReading";
import type { LookupSignal } from "../generated/LookupSignal";
import type { LookupStatus } from "../generated/LookupStatus";
import type { LookupSuggestion } from "../generated/LookupSuggestion";
import { ppm, said } from "../i18n";

interface LookupState {
  status: LookupStatus | null;
  /** The list of signals as written. */
  text: string;
  reading: LookupReading;
  formula: string;
  /** What the project offers; null without a project. */
  suggestion: LookupSuggestion | null;
  /** The list as it was last taken from the project; tells whether the user changed it. */
  taken: string;
  fixed: boolean;
  tolerance: string;
  searching: boolean;
  answer: LookupAnswer | null;
  /** Row of the compound shown in detail. */
  chosen: number | null;
  drawings: ReadonlyMap<number, Candidate | null>;
  trouble: string | null;
}

/** Constitutions shown. */
const MOST = 50;

const NOTHING: LookupReading = { signals: [], unread: [] };

export const useLookup = create<LookupState>(() => ({
  status: null,
  text: "",
  reading: NOTHING,
  formula: "",
  suggestion: null,
  taken: "",
  fixed: false,
  tolerance: "1.0",
  searching: false,
  answer: null,
  chosen: null,
  drawings: new Map(),
  trouble: null,
}));

const set = useLookup.setState;

onEvent(event => {
  if (event.event === "lookup") set({ status: event.status });
  // What was found for one substance must not stand beside another one.
  if (event.event === "project_changed") {
    set({
      answer: null,
      chosen: null,
      drawings: new Map(),
      trouble: null,
      text: "",
      reading: NOTHING,
      taken: "",
      formula: "",
    });
  }
});

/** Runs something and shows the reason in the window if it does not work. */
async function attempt<T>(work: Promise<T>): Promise<T | null> {
  try {
    const result = await work;
    set({ trouble: null });
    return result;
  } catch (error) {
    set({ trouble: error instanceof Refused ? said(error.text) : String(error) });
    return null;
  }
}

async function change(method: string, params: unknown = null): Promise<void> {
  const status = await attempt(request<LookupStatus>(method, params));
  if (status) set({ status });
}

export const download = () => change("lookup.download", { agreed: true });
export const pause = () => change("lookup.pause");
export const takeFile = (path: string) => change("lookup.use_file", { path });

export async function remove(): Promise<void> {
  set({ answer: null, chosen: null, drawings: new Map() });
  await change("lookup.remove");
}

const KINDS = ["C", "CH", "CH2", "CH3"];

export function written(signals: readonly LookupSignal[]): string {
  return signals.map(s => ppm(s.shift) + (s.hydrogens === null ? "" : ` (${KINDS[s.hydrogens] ?? "C"})`)).join(", ");
}

/** Called when the window opens. */
export async function begin(): Promise<void> {
  await change("lookup.status");
  const suggestion = await attempt(request<LookupSuggestion | null>("lookup.suggest"));
  set({ suggestion });
  const { text, taken } = useLookup.getState();
  // A list somebody wrote stays; one taken from the project follows the project.
  if (suggestion && suggestion.signals.length > 0 && (text === "" || text === taken)) takeFromProject();
}

export function takeFromProject(): void {
  const { suggestion } = useLookup.getState();
  if (!suggestion) return;
  const text = written(suggestion.signals);
  set({ taken: text, formula: suggestion.formula ?? "" });
  write(text);
}

let latest = 0;

export function write(text: string): void {
  set({ text });
  const mine = ++latest;
  void request<LookupReading>("lookup.read", { text }).then(reading => {
    if (mine === latest) set({ reading });
  });
}

export async function search(): Promise<void> {
  const { reading, formula, fixed, tolerance } = useLookup.getState();
  set({ searching: true, answer: null, chosen: null, drawings: new Map() });
  const answer = await attempt(
    request<LookupAnswer>("lookup.search", {
      signals: reading.signals,
      formula: formula.trim() || null,
      tolerance: fixed ? Number(tolerance.replace(",", ".")) : null,
      most: 200,
    }),
  );
  set({ searching: false, answer, chosen: answer?.found.hits[0]?.id ?? null });
  if (!answer) return;
  const shown = families(answer.found.hits).map(f => f.hit.id);
  // The first ones at once, the rest while they are read.
  for (const compounds of [shown.slice(0, 8), shown.slice(8)]) {
    if (compounds.length === 0) continue;
    const drawings = await request<LookupDrawing[]>("lookup.drawings", { compounds }).catch(() => []);
    if (useLookup.getState().answer !== answer) return;
    set(s => ({ drawings: new Map([...s.drawings, ...drawings.map(d => [d.compound, d.drawing] as const)]) }));
  }
}

export interface Family {
  /** The entry that fits best. */
  hit: LookupHit;
  /** Further entries with the same constitution. */
  others: LookupHit[];
}

/**
 * One line per constitution, measured and predicted shifts apart. Stereoisomers would otherwise fill the list, and shifts
 * like these do not decide between them.
 */
export function families(hits: readonly LookupHit[]): Family[] {
  const found = new Map<string, Family>();
  for (const hit of hits) {
    const key = `${hit.source} ${hit.inchikey.slice(0, 14) || hit.id}`;
    const family = found.get(key);
    if (family) family.others.push(hit);
    else found.set(key, { hit, others: [] });
  }
  return [...found.values()].slice(0, MOST);
}

export function paired(hit: LookupHit): number {
  return hit.lines.filter(l => l.reference !== null).length;
}
