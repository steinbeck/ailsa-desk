/**
 * What can be done with the spectra on the stage, for tooltips, keys, menu and the search for actions. Also found by the
 * names other programs use: `.ph`, `apk`, `abs`.
 */
import { type Action, provideActions, provideSource } from "../core/actionList";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { allOf, useProject } from "../core/project";
import { goTo, useStage } from "../core/stage";
import type { Spectrum } from "../generated/Spectrum";
import { type Key, tr } from "../i18n";
import { askFormula } from "../workbench/FormulaDialog";
import { chooseIn } from "./region";
import {
  type Arrangement,
  arrange,
  lookAtAll,
  lookBack,
  nextCrosshair,
  openPanel,
  type Panel,
  setTool,
  show,
  type Tool,
  useViews,
  zoomBy,
} from "./views";

/** Tools in the order of the bar. `only`: dimensions a spectrum must have; `ppm`: only for NMR. */
export const TOOLS: readonly { id: Tool; keys: string; only?: 1 | 2; ppm?: true; also: readonly string[] }[] = [
  { id: "zoom", keys: "Escape", also: ["enlarge", "vergrößern", "basic tool", ".zx"] },
  { id: "peak", keys: "K", also: ["peak picking", "Peaks", "threshold", "Schwelle", ".pp", "pps", "ppf"] },
  { id: "integral", keys: "I", only: 1, ppm: true, also: ["integrate", "integrieren", ".int", "range", "Bereich"] },
  { id: "multiplet", keys: "J", only: 1, ppm: true, also: ["coupling constant", "Kopplungskonstante", "J"] },
  { id: "slice", keys: "S", only: 2, also: ["row", "column", "Zeile", "Spalte", "trace", "rsr", "rsc"] },
  { id: "reference", keys: "R", ppm: true, also: ["calibrate", "kalibrieren", "TMS", ".cal", "sref"] },
  { id: "assign", keys: "A", ppm: true, also: ["assignment", "Zuordnung"] },
];

export function shownSpectra(): Spectrum[] {
  const { entities } = useProject.getState();
  return useViews.getState().shown.flatMap(id => {
    const spectrum = entities.get(id);
    return spectrum?.type === "spectrum" ? [spectrum] : [];
  });
}

/** The one the tools and the panel are about. */
export function activeSpectrum(): Spectrum | undefined {
  const list = shownSpectra();
  return list.find(s => s.id === useViews.getState().active) ?? list.at(-1);
}

export const hasDiagonal = (s: Spectrum): boolean => s.axes.length === 2 && s.axes[0]?.nucleus === s.axes[1]?.nucleus;

export const isUseful = (tool: (typeof TOOLS)[number], spectra: readonly Spectrum[]): boolean =>
  // The past can be looked at, but nothing entered.
  (useProject.getState().past === null || tool.id === "zoom" || tool.id === "slice") &&
  spectra.some(s => (!tool.only || s.axes.length === tool.only) && (!tool.ppm || s.axes[0]?.unit === "ppm"));

const onStage = () => useStage.getState().view === "spectra" && shownSpectra().length > 0;

const tools: Action[] = TOOLS.map(tool => ({
  id: `spectrum.tool.${tool.id}`,
  group: "spectra",
  name: () => tr("action.tool", { what: tr(`tools.${tool.id}` as Key) }),
  keys: tool.keys,
  scope: "spectrum",
  also: tool.also,
  can: () => onStage() && isUseful(tool, shownSpectra()),
  on: () => useViews.getState().tool === tool.id,
  act: () => setTool(tool.id),
}));

const panel = (id: Panel, also: string[]): Action => ({
  id: `spectrum.panel.${id}`,
  group: "spectra",
  name: () => tr("action.panel", { what: tr(`panel.${id}`) }),
  also,
  can: () => shownSpectra().length > 0,
  on: () => useViews.getState().panel === id,
  act: () => {
    goTo("spectra");
    openPanel(id);
  },
});

const arrangement = (id: Arrangement, also: string[]): Action => ({
  id: `spectrum.arrange.${id}`,
  group: "spectra",
  name: () => tr("action.arrange", { what: tr(`overlay.${id}`) }),
  also,
  can: () => shownSpectra().length > 1,
  on: () => useViews.getState().arrangement === id,
  act: () => arrange(id),
});

const nearer = (id: string, factor: number, keys: string, also: string[]): Action => ({
  id: `spectrum.${id}`,
  group: "spectra",
  name: () => tr(`action.${id}` as Key),
  keys,
  scope: "spectrum",
  also,
  can: onStage,
  act: () => {
    for (const s of shownSpectra()) zoomBy(s.id, factor);
  },
});

const others: Action[] = [
  nearer("zoomIn", 0.5, "Z", ["zoom in", "magnify", "vergrößern", "näher"]),
  nearer("zoomOut", 2, "Shift+Z", ["zoom out", "verkleinern", "weiter weg"]),
  {
    id: "spectrum.region",
    group: "spectra",
    name: () => tr("action.region"),
    keys: "B",
    scope: "spectrum",
    also: ["box", "range", "area", "select", "Bereich", "auswählen", "Ausschnitt", "zoom"],
    can: onStage,
    act: () => {
      // Several on one axis share a view, which has the name of the first.
      const active = activeSpectrum()?.id;
      for (const view of [...(active ? [active] : []), ...shownSpectra().map(s => s.id)]) if (chooseIn(view)) return;
    },
  },
  {
    id: "spectrum.all",
    group: "spectra",
    name: () => tr("action.lookAtAll"),
    keys: "F",
    scope: "spectrum",
    also: ["full", ".all", "ganz", "reset zoom"],
    can: onStage,
    act: () => {
      for (const s of shownSpectra()) lookAtAll(s.id);
    },
  },
  {
    id: "spectrum.back",
    group: "spectra",
    name: () => tr("action.lookBack"),
    also: ["zoom out", ".zl", "previous zoom"],
    can: onStage,
    act: () => {
      const s = activeSpectrum();
      if (s) lookBack(s.id);
    },
  },
  {
    id: "spectrum.crosshair",
    group: "spectra",
    name: () => tr("action.crosshair"),
    keys: "C",
    scope: "spectrum",
    also: ["cursor", "Fadenkreuz", "diagonal"],
    can: onStage,
    on: () => useViews.getState().crosshair !== "off",
    act: () => nextCrosshair(shownSpectra().some(hasDiagonal)),
  },
  {
    id: "spectrum.auto_phase",
    group: "spectra",
    name: () => tr("action.autoPhase", { what: activeSpectrum()?.label ?? "" }),
    also: ["apk", "apks", "automatic phase", "Phasenkorrektur"],
    can: () => onStage() && (activeSpectrum()?.versions.some(v => v.raw) ?? false),
    act: () => {
      const s = activeSpectrum();
      if (s) return attempt(run("spectrum.auto_phase", { spectrum: s.id }));
    },
  },
  {
    id: "spectrum.pick",
    group: "spectra",
    name: () => tr("action.pickPeaks"),
    also: ["peak picking", "pp", "pps", "pp2d", "auto pick"],
    can: onStage,
    act: () => {
      const s = activeSpectrum();
      if (s) return attempt(run("peaks.pick", { spectrum: s.id, min_snr: 8 }));
    },
  },
  {
    id: "spectrum.integrate",
    group: "spectra",
    name: () => tr("action.detectRanges"),
    also: ["int", "intser", "auto integrate", "Integrale"],
    can: () => onStage() && activeSpectrum()?.axes.length === 1 && activeSpectrum()?.axes[0]?.unit === "ppm",
    act: () => {
      const s = activeSpectrum();
      if (!s) return;
      openPanel("integrals");
      return attempt(run("ranges.detect", { spectrum: s.id, min_snr: 8 }));
    },
  },
  panel("signals", ["peak list", "Peakliste"]),
  panel("integrals", ["integral list", "Integralliste", "multiplet"]),
  panel("process", [
    ".ph",
    "phase",
    "window function",
    "baseline",
    "baseline correction",
    "Basislinie",
    "abs",
    "bas",
    "em",
    "gm",
    "ft",
    "efp",
    "zero filling",
    "apodization",
    "Fensterfunktion",
  ]),
  {
    id: "formula.from_mass",
    group: "case",
    name: () => tr("mass.title"),
    also: ["HRMS", "exact mass", "exakte Masse", "elemental composition", "Summenformel"],
    act: () => askFormula(null),
  },
  panel("scans", ["scan", "retention time", "MS2", "Retentionszeit"]),
  panel("about", ["experiment type", "Experimenttyp", "resolution", "Auflösung", "pulse program"]),
  arrangement("beside", ["tile"]),
  arrangement("over", ["overlay", "superimpose", ".md", "überlagern"]),
  arrangement("stacked", ["stack", "stapeln"]),
];

provideActions([...tools, ...others]);

/** Every spectrum by its name, so that `hsqc` finds it. */
provideSource(() =>
  allOf(useProject.getState().entities, "spectrum").map(s => ({
    id: `spectrum.show.${s.id}`,
    group: "spectra" as const,
    name: () => tr("action.show", { what: s.label }),
    also: [s.kind],
    on: () => useViews.getState().shown.includes(s.id),
    act: () => {
      goTo("spectra");
      show(s.id, false);
    },
  })),
);
