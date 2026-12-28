/**
 * Settings for raw data while somebody tries them out. The picture follows every movement; the project learns about it only
 * when the settings are applied (`spectrum.process`).
 */
import { create } from "zustand";
import { type Data, Refused, request, run } from "../core/client";
import { latest } from "../core/latest";
import { attempt } from "../core/notice";
import { useProject } from "../core/project";
import type { DimRecipe } from "../generated/DimRecipe";
import type { Recipe } from "../generated/Recipe";
import type { Spectrum } from "../generated/Spectrum";
import type { Suggestion } from "../generated/Suggestion";
import type { Text } from "../generated/Text";
import type { TraceAt } from "../generated/TraceAt";
import { said, tr } from "../i18n";
import { fetchSpectrum, type SpectrumData, type SpectrumHead, unpack } from "./data";
import { pivoted } from "./phase";

/** A row or column of the matrix with the phases tried out. */
export interface Line extends TraceAt {
  size: number;
  first: number;
  step: number;
  values: Float32Array;
}

/** The recorded signal, condensed to the columns of the screen: pairs of lowest and highest value, 1 is the largest. */
export interface RecordedSignal {
  dimension: number;
  columns: number;
  points: number;
  seconds: number;
  delay: number;
  before: Float32Array;
  after: Float32Array;
  window: Float32Array;
}

interface BenchState {
  /** Spectrum on the bench. */
  id: string | null;
  /** Usual settings; `null` until they are known. */
  usual: Recipe | null;
  /** Settings of the version this began with. */
  before: Recipe | null;
  /** Settings as the controls show them. */
  recipe: Recipe | null;
  pivots: readonly number[];
  traces: readonly TraceAt[];
  magnitudeOnly: boolean;
  /** Why the phase found automatically needs a look, and where it comes from if not from the lines. */
  doubt: Text | null;
  note: Text | null;
  /** Dimension the controls act on, slowest first. */
  dimension: number;
  /** The settings differ from what is used; the plot shows the preview. */
  touched: boolean;
  data: SpectrumData | null;
  lines: readonly Line[];
  signal: RecordedSignal | null;
  failure: string | null;
}

const EMPTY: BenchState = {
  id: null,
  usual: null,
  before: null,
  recipe: null,
  pivots: [],
  traces: [],
  magnitudeOnly: false,
  doubt: null,
  note: null,
  dimension: 0,
  touched: false,
  data: null,
  lines: [],
  signal: null,
  failure: null,
};

export const useBench = create<BenchState>(() => EMPTY);

/** Points recorded in the dimension the controls act on. After a change of the dimension the picture of the other one stays
 * for a moment; its number of points must not. */
export const measuredPoints = (s: Pick<BenchState, "signal" | "dimension">): number | null =>
  s.signal && s.signal.dimension === s.dimension ? s.signal.points : null;

/** Sizes worth offering: from half the recorded points to eight times as many. Only the one in use while they are unknown. */
export function sizesFor(points: number | null, used: number): number[] {
  if (points === null) return [used];
  const least = 2 ** Math.ceil(Math.log2(Math.max(2, points / 2)));
  return [...new Set([least, least * 2, least * 4, least * 8, used])].sort((a, b) => a - b);
}

/**
 * Settings as the controls show them. Found automatically, they have their pivot at the edge and leave the size open;
 * people turn around the largest signal and want to see the number.
 */
function shownAs(recipe: Recipe, pivots: readonly number[], usual: Recipe): Recipe {
  return {
    ...recipe,
    dims: recipe.dims.map((d, i) => {
      const sized = d.size === 0 ? { ...d, size: usual.dims[i]?.size ?? 0 } : d;
      return d.pivot === 0 && !d.magnitude ? pivoted(sized, pivots[i] ?? 0) : sized;
    }),
  };
}

const fail = (error: unknown) =>
  useBench.setState({ failure: error instanceof Refused ? said(error.text) : String(error) });

interface Question {
  id: string;
  recipe: Recipe;
}

let scaled = "";
const askSpectrum = latest(
  ({ id, recipe }: Question) =>
    request<Data<SpectrumHead>>("spectrum.preview", { spectrum: id, recipe, want: { show: "spectrum" } }),
  (reply, { recipe }) => {
    const data = unpack(reply);
    const transform = recipe.dims.map(d => `${JSON.stringify(d.window)} ${d.size} ${d.magnitude}`).join();
    // Turning a phase makes lines lower and higher; the scale must not breathe with them.
    if (transform === scaled) data.high = Math.max(data.high, useBench.getState().data?.high ?? 0);
    scaled = transform;
    useBench.setState({ data, failure: null });
  },
  fail,
);

const askLines = latest(
  ({ id, recipe, traces }: Question & { traces: readonly TraceAt[] }) =>
    request<Data<{ traces: Omit<Line, "values">[] }>>("spectrum.preview", {
      spectrum: id,
      recipe,
      want: { show: "traces", traces },
    }),
  ({ head, bytes }) => {
    let at = 0;
    const lines = head.traces.map(t => {
      const values = new Float32Array(bytes, at * 4, t.size);
      at += t.size;
      return { ...t, values };
    });
    useBench.setState({ lines, failure: null });
  },
  fail,
);

const COLUMNS = 480;
const askSignal = latest(
  ({ id, recipe, dimension }: Question & { dimension: number }) =>
    request<Data<{ columns: number; points: number; seconds: number; delay: number }>>("spectrum.preview", {
      spectrum: id,
      recipe,
      want: { show: "signal", dimension, columns: COLUMNS },
    }),
  ({ head, bytes }, { dimension }) => {
    const n = head.columns;
    const values = new Float32Array(bytes);
    useBench.setState({
      signal: {
        ...head,
        dimension,
        before: values.subarray(0, 2 * n),
        after: values.subarray(2 * n, 4 * n),
        window: values.subarray(4 * n),
      },
    });
  },
  fail,
);

function look(what: { spectrum: boolean; signal: boolean }): void {
  const { id, recipe, traces, dimension } = useBench.getState();
  if (!id || !recipe) return;
  if (what.spectrum) {
    if (traces.length > 0) askLines({ id, recipe, traces });
    askSpectrum({ id, recipe });
  }
  if (what.signal) askSignal({ id, recipe, dimension });
}

/** Puts a spectrum on the bench. Its picture stays the one in use until something is changed. */
export async function bench(spectrum: Spectrum): Promise<void> {
  const own = spectrum.versions.find(v => v.recipe)?.recipe ?? null;
  const now = useBench.getState();
  if (now.id === spectrum.id && JSON.stringify(now.before) === JSON.stringify(own)) return;
  clearBench();
  useBench.setState({ ...EMPTY, id: spectrum.id, before: own, dimension: spectrum.axes.length - 1 });
  try {
    const found = await request<Suggestion>("spectrum.suggest", { spectrum: spectrum.id });
    if (useBench.getState().id !== spectrum.id) return;
    // Settings found automatically have their pivot at the edge; people turn around the largest signal.
    const placed = (r: Recipe) => shownAs(r, found.pivots, found.recipe);
    useBench.setState({
      usual: placed(found.recipe),
      recipe: placed(own ?? found.recipe),
      pivots: found.pivots,
      traces: found.traces,
      magnitudeOnly: found.magnitude_only,
    });
    // What the app would say of its own phase; a version somebody has made by hand carries no doubt.
    if (!own) useBench.setState({ doubt: found.doubt, note: found.note });
    look({ spectrum: false, signal: true });
    const { recipe, traces } = useBench.getState();
    if (recipe && traces.length > 0) askLines({ id: spectrum.id, recipe, traces });
  } catch (error) {
    fail(error);
  }
}

export function clearBench(): void {
  askSpectrum.drop();
  askLines.drop();
  askSignal.drop();
  useBench.setState(EMPTY);
}

export function setDimension(dimension: number): void {
  useBench.setState({ dimension });
  look({ spectrum: false, signal: true });
}

/** Tries other settings. */
export function tryOut(change: (recipe: Recipe) => Recipe, signal = false): void {
  const { recipe } = useBench.getState();
  if (!recipe) return;
  useBench.setState({ recipe: change(recipe), touched: true });
  look({ spectrum: true, signal });
}

/** Tries other settings of the dimension the controls act on. */
export function tryDimension(change: (d: DimRecipe) => DimRecipe, signal = false): void {
  const { dimension } = useBench.getState();
  tryOut(r => ({ ...r, dims: r.dims.map((d, i) => (i === dimension ? change(d) : d)) }), signal);
}

/** Moves the pivot; alone this changes nothing of the spectrum and does not count as another setting. */
export function setPivot(dimension: number, pivot: number): void {
  const { recipe } = useBench.getState();
  if (!recipe) return;
  const at = Math.min(1, Math.max(0, pivot));
  useBench.setState({
    recipe: { ...recipe, dims: recipe.dims.map((d, i) => (i === dimension ? pivoted(d, at) : d)) },
    dimension,
  });
}

export function setTraces(traces: readonly TraceAt[]): void {
  const { id, recipe } = useBench.getState();
  useBench.setState({ traces });
  if (!id || !recipe) return;
  if (traces.length > 0) askLines({ id, recipe, traces });
  else useBench.setState({ lines: [] });
}

/** Phases found by the app for the present windows and sizes. */
export async function phaseAutomatically(): Promise<void> {
  const { id, recipe } = useBench.getState();
  if (!id || !recipe) return;
  const found = await attempt(request<Suggestion>("spectrum.suggest", { spectrum: id, recipe }));
  if (!found || useBench.getState().id !== id) return;
  useBench.setState({ doubt: found.doubt, note: found.note });
  tryOut(r => ({
    ...r,
    dims: r.dims.map((d, i) => {
      const phase = found.recipe.dims[i];
      return phase && !d.magnitude ? pivoted({ ...d, ...pick(phase) }, d.pivot) : d;
    }),
  }));
}

const pick = ({ phase0, phase1, pivot }: DimRecipe) => ({ phase0, phase1, pivot });

/** Back to the settings the app would choose. */
export function usualSettings(): void {
  const { usual } = useBench.getState();
  if (usual) tryOut(() => usual, true);
}

/** Back to the picture in use. */
export function discard(): void {
  const { before, usual, pivots } = useBench.getState();
  askSpectrum.drop();
  const placed = before && usual && shownAs(before, pivots, usual);
  useBench.setState({ recipe: placed ?? usual, touched: false, data: null, failure: null, doubt: null, note: null });
  look({ spectrum: false, signal: true });
}

export async function applySettings(): Promise<void> {
  const { id, recipe } = useBench.getState();
  if (!id || !recipe) return;
  if ((await attempt(run("spectrum.process", { spectrum: id, recipe }))) === null) return;
  if (useBench.getState().id === id) useBench.setState({ before: recipe });
  const spectrum = useProject.getState().entities.get(id);
  // The preview stays until the numbers of the new version are there, so that the old picture does not flash up.
  if (spectrum?.type === "spectrum") await fetchSpectrum(spectrum).catch(() => null);
  if (useBench.getState().recipe === recipe) useBench.setState({ touched: false, data: null });
}

/** The preview if there is one for this spectrum. */
export function usePreview(id: string): SpectrumData | null {
  return useBench(s => (s.id === id && s.touched ? s.data : null));
}

/** Somebody has looked and is content: the version stays as it is and loses its doubt. */
export async function keepPhase(spectrum: Spectrum): Promise<void> {
  const recipe = spectrum.versions.find(v => v.recipe)?.recipe;
  if (recipe) await attempt(run("spectrum.process", { spectrum: spectrum.id, recipe }, tr("process.phaseSeen")));
}
