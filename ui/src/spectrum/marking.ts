/** What is under way with signals before it is recorded: the threshold and what it would find, a signal being moved, a menu. */
import { create } from "zustand";
import { Refused, request, run } from "../core/client";
import { latest } from "../core/latest";
import { attempt } from "../core/notice";
import { allOf, useProject } from "../core/project";
import { useSelection } from "../core/selection";
import type { Peak } from "../generated/Peak";
import { said } from "../i18n";

export const USUAL_THRESHOLD = 8;

interface MarkingState {
  /** Multiple of the noise above which signals are looked for, by spectrum. */
  threshold: Readonly<Record<string, number>>;
  /** What the threshold would find, before it is picked. */
  found: { spectrum: string; min_snr: number; peaks: readonly Peak[] } | null;
  failure: string | null;
  /** A signal that follows the pointer or the arrow keys and has not arrived yet. */
  moving: { id: string; at: readonly number[] } | null;
  /** Menu for signals at a place of the window. */
  menu: { ids: readonly string[]; x: number; y: number } | null;
}

export const useMarking = create<MarkingState>(() => ({
  threshold: {},
  found: null,
  failure: null,
  moving: null,
  menu: null,
}));

const ask = latest(
  ({ spectrum, min_snr }: { spectrum: string; min_snr: number }) =>
    request<Peak[]>("peaks.preview", { spectrum, min_snr }),
  (peaks, { spectrum, min_snr }) => useMarking.setState({ found: { spectrum, min_snr, peaks }, failure: null }),
  error => useMarking.setState({ found: null, failure: error instanceof Refused ? said(error.text) : String(error) }),
);

export function setThreshold(spectrum: string, min_snr: number): void {
  const level = Math.max(2, min_snr);
  useMarking.setState(s => ({ threshold: { ...s.threshold, [spectrum]: level } }));
  ask({ spectrum, min_snr: level });
}

/** Spectra are numbered anew in each project; a height chosen in one says nothing about the next. */
useProject.subscribe((now, before) => {
  if (now.opened !== before.opened) useMarking.setState({ threshold: {}, found: null });
});

/** Shows what the present threshold would find. */
export function lookForSignals(spectrum: string, usual: number): void {
  setThreshold(spectrum, useMarking.getState().threshold[spectrum] ?? usual);
}

export function forgetFound(): void {
  ask.drop();
  if (useMarking.getState().found) useMarking.setState({ found: null });
}

export async function pickSignals(spectrum: string, min_snr: number): Promise<void> {
  await attempt(run("peaks.pick", { spectrum, min_snr }));
}

export const openMenu = (ids: readonly string[], x: number, y: number): void =>
  useMarking.setState({ menu: { ids, x, y } });
export const closeMenu = (): void => useMarking.setState({ menu: null });

let arrival: ReturnType<typeof setTimeout> | null = null;

/** Lets a signal follow; `arrive` ends the movement and records it. */
export function moveSignal(id: string, at: readonly number[]): void {
  if (arrival) clearTimeout(arrival);
  arrival = null;
  useMarking.setState({ moving: { id, at } });
}

export async function arrive(): Promise<void> {
  if (arrival) clearTimeout(arrival);
  arrival = null;
  const { moving } = useMarking.getState();
  if (!moving) return;
  await attempt(run("peaks.move", { peak: moving.id, at: [...moving.at] }));
  if (useMarking.getState().moving === moving) useMarking.setState({ moving: null });
}

/** With the arrow keys: many small steps are one movement, over when the keys rest. */
export function arriveSoon(): void {
  if (arrival) clearTimeout(arrival);
  arrival = setTimeout(() => void arrive(), 700);
}

export function stayWhereItWas(): boolean {
  if (arrival) clearTimeout(arrival);
  arrival = null;
  if (!useMarking.getState().moving) return false;
  useMarking.setState({ moving: null });
  return true;
}

/** The chosen signals and integrals of a spectrum. */
export function chosenIn(spectrum: string): { peaks: string[]; ranges: string[] } {
  const { picked } = useSelection.getState();
  const { entities } = useProject.getState();
  const mine = <T extends { id: string; spectrum: string }>(list: readonly T[]) =>
    list.filter(e => e.spectrum === spectrum && picked.has(e.id)).map(e => e.id);
  return { peaks: mine(allOf(entities, "peak")), ranges: mine(allOf(entities, "range")) };
}

export async function removeChosen(spectrum: string): Promise<void> {
  const { peaks, ranges } = chosenIn(spectrum);
  if (peaks.length > 0) await attempt(run("peaks.remove", { peaks }));
  if (ranges.length > 0) await attempt(run("ranges.remove", { ranges }));
}
