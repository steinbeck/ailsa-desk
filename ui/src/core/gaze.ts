/** Where the AI is looking, and the window going there with it. */
import { create } from "zustand";
import type { AxisInfo } from "../generated/AxisInfo";
import type { Entity } from "../generated/Entity";
import type { Spectrum } from "../generated/Spectrum";
import { type Axis, limited, type Span } from "../spectrum/scale";
import { activate, forgetLevel, look, lookAtAll, type Seen, setLevel, show, useViews } from "../spectrum/views";
import { useProject } from "./project";
import { pickMany } from "./selection";
import { goTo, type View } from "./stage";

/** A spectrum, and the part of it that is looked at. */
export interface Gaze {
  spectrum: string;
  /** Vertical axis first, each in the direction of the axis; null: all of it. */
  region: readonly Span[] | null;
  /** 2D: lowest contour as a multiple of the noise. 1D: height against that of the whole spectrum. */
  level: number | null;
}

/** What a tool is about: a view of the window, a part of a spectrum, things to pick. */
export interface Place {
  view: View | null;
  gaze: Gaze | null;
  picked: readonly string[];
}

interface GazeState {
  /** Shown as a frame in the spectrum until the AI looks elsewhere. */
  gaze: Gaze | null;
  /** Where it was last, for somebody who follows it only now. */
  last: Place | null;
}
export const useGaze = create<GazeState>(() => ({ gaze: null, last: null }));

type Entities = ReadonlyMap<string, Entity>;

const isPair = (x: unknown): x is [number, number] =>
  Array.isArray(x) && x.length === 2 && x.every(v => typeof v === "number" && Number.isFinite(v));

/** Shifts fall from left to right and from top to bottom, whichever end was named first. */
function directed([a, b]: [number, number], axis: AxisInfo): Span {
  const falling = axis.unit === "ppm" || axis.unit === "1/cm";
  return falling === a > b ? [a, b] : [b, a];
}

/** A region as the tools take it; null if it does not fit the spectrum. */
export function regionOf(wish: unknown, spectrum: Spectrum): readonly Span[] | null {
  if (!Array.isArray(wish) || wish.length !== spectrum.axes.length || !wish.every(isPair)) return null;
  return wish.map((pair, i) => directed(pair, spectrum.axes[i] as AxisInfo));
}

const strings = (x: unknown): string[] =>
  typeof x === "string" ? [x] : Array.isArray(x) ? x.filter(v => typeof v === "string") : [];

const VIEWS: Readonly<Record<string, View>> = {
  links_look: "links",
  links_set: "links",
  links_add: "links",
  links_remove: "links",
  what_if: "doubts",
  why_nothing: "doubts",
  stability_look: "doubts",
  candidate_look: "compare",
  result_look: "compare",
  hypothesis: "compare",
  compare_look: "compare",
  common_look: "compare",
  candidates_judge: "compare",
};

/** Where a tool looks or changes something. Null: nowhere in particular. */
export function placeOf(tool: string, input: unknown, entities: Entities): Place | null {
  const wish = (typeof input === "object" && input ? input : {}) as Record<string, unknown>;
  const name = tool.replace(/\W/g, "_");
  const things = ["peaks", "peak", "signal", "ranges", "range", "links", "atoms", "atom"].flatMap(k =>
    strings(wish[k]),
  );
  const picked = things.filter(id => entities.has(id));
  // A signal lies in a spectrum even if the tool does not name it.
  const own = picked.map(id => entities.get(id)).find(e => e?.type === "peak" || e?.type === "range");
  const id = strings(wish["spectrum"])[0] ?? (own && "spectrum" in own ? own.spectrum : undefined);
  const spectrum = id ? entities.get(id) : undefined;
  if (spectrum?.type === "spectrum") {
    const { level, gain } = wish;
    const height = spectrum.axes.length > 1 ? level : gain;
    const gaze = {
      spectrum: spectrum.id,
      region: regionOf(wish["region"], spectrum),
      level: typeof height === "number" && height > 0 ? height : null,
    };
    return { view: "spectra", gaze, picked };
  }
  const view = VIEWS[name] ?? null;
  return view || picked.length > 0 ? { view, gaze: null, picked } : null;
}

function axisOf(info: AxisInfo, shift: number): Axis {
  const step = info.size > 1 ? (info.last - info.first) / (info.size - 1) : 1;
  return { size: info.size, first: info.first + shift, step, nucleus: info.nucleus, unit: info.unit };
}

/** Air around the frame, so that all four sides are to be seen. */
const AIR = 0.12;

export function around(region: readonly Span[], spectrum: Spectrum): Seen {
  const wide = region.map(([a, b], i) => {
    const air = (b - a) * AIR;
    return limited([a - air, b + air], axisOf(spectrum.axes[i] as AxisInfo, spectrum.reference[i] ?? 0));
  });
  const [first, second] = wide as [Span, Span | undefined];
  return second ? { x: second, y: first } : { x: first, y: null };
}

/** What this module set last, by spectrum: only that is taken back, never a view a person chose. */
const placed = new Map<string, { seen?: Seen; level?: number }>();

/** Shows a place in the window. */
export function goToPlace({ view, gaze, picked }: Place): void {
  if (view) goTo(view);
  if (picked.length > 0) pickMany(picked);
  if (!gaze) return;
  const id = gaze.spectrum;
  const spectrum = useProject.getState().entities.get(id);
  if (spectrum?.type !== "spectrum") return;
  const { shown, arrangement, seen, level } = useViews.getState();
  if (arrangement === "beside" && shown.includes(id)) activate(id);
  else show(id, false);
  const mine = placed.get(id);
  const untouched = mine?.seen !== undefined && seen[id] === mine.seen;
  if (gaze.region) {
    const next = around(gaze.region, spectrum);
    // One step back leads to what the person saw, not to where the AI was before.
    look(id, next, !untouched);
    placed.set(id, { ...mine, seen: next });
  } else if (picked.length === 0) lookAtAll(id, !untouched);
  if (gaze.level !== null) {
    setLevel(id, gaze.level);
    placed.set(id, { ...placed.get(id), level: gaze.level });
  } else if (!gaze.region && mine?.level !== undefined && level[id] === mine.level) forgetLevel(id);
}

/** Set while the AI waits: during a pause, a question, or while the person works by hand. */
let isWaiting = false;

/**
 * The AI turns to something; with `follow` the window does as well. A call that arrives while the AI waits is not carried
 * out yet, and nothing moves under the hands of the person.
 */
export function turnTo(tool: string, input: unknown, follow: boolean): void {
  const place = placeOf(tool, input, useProject.getState().entities);
  if (!place) return;
  // Picking atoms is no look at another place.
  if (place.gaze || place.view) useGaze.setState(s => ({ gaze: isWaiting ? s.gaze : place.gaze, last: place }));
  if (follow && !isWaiting && useProject.getState().past === null) goToPlace(place);
}

/** The AI stops for a while; while the person works by hand, its frame would only be in the way. */
export function wait(byHand: boolean): void {
  isWaiting = true;
  if (byHand) useGaze.setState({ gaze: null });
}

/** The AI goes on, with what it wanted to look at last. */
export function goAhead(follow: boolean): void {
  if (!isWaiting) return;
  isWaiting = false;
  useGaze.setState(s => ({ gaze: s.last?.gaze ?? null }));
  if (follow) catchUp();
}

/** Height that makes the highest line of a section fill the picture, as the AI got it. Called once the data are there. */
export function fillHeight(id: string, factor: number): void {
  const { gaze } = useGaze.getState();
  const seen = useViews.getState().seen[id];
  if (gaze?.spectrum !== id || gaze.level !== null || placed.get(id)?.seen !== seen || !seen) return;
  setLevel(id, factor);
  placed.set(id, { ...placed.get(id), level: factor });
}

/** Goes to where the AI is at the moment. */
export function catchUp(): void {
  const { last } = useGaze.getState();
  if (last && useProject.getState().past === null) goToPlace(last);
}

export function looksAway(): void {
  isWaiting = false;
  useGaze.setState({ gaze: null, last: null });
}
