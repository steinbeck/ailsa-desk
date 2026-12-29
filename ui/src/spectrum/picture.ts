/** Saving a spectrum as a picture, drawn by the core so that it can be printed, and showing what the stage shows. */
import { type Action, provideActions, provideSource } from "../core/actionList";
import { saveExport } from "../core/output";
import { allOf, useProject } from "../core/project";
import type { PictureWish } from "../generated/PictureWish";
import type { Spectrum } from "../generated/Spectrum";
import { language, tr } from "../i18n";
import { useBench } from "./bench";
import { grouped } from "./layers";
import { activeSpectrum, shownSpectra } from "./spectrumActions";
import { useViews } from "./views";

/** Units of the drawing; its text is 12 high. */
const WIDTH = 1000;
/** Longest edge of a PNG: 17 cm at 450 dots per inch, a page of a journal. */
const PIXELS = 3000;

const frameOf = (id: string) => document.querySelector(`.plot-frame[data-id="${id}"] .plot`);

/** Height of the picture, so that it has the shape of the one on the stage. */
function heightOf(id: string, two: boolean): number {
  const box = frameOf(id)?.getBoundingClientRect();
  const shape = box && box.width > 0 ? box.height / box.width : two ? 0.85 : 0.5;
  return Math.round(WIDTH * Math.min(1.4, Math.max(0.35, shape)));
}

/**
 * What the core has to draw: section, lowest contour or magnification as on the stage. 1D spectra that share a picture there
 * are drawn one below the other, also if they lie on top of each other on the stage: without colour nobody could tell them
 * apart in print.
 */
export function pictureOf(spectrum: Spectrum): Partial<PictureWish> {
  const { seen, level, arrangement } = useViews.getState();
  const two = spectrum.axes.length === 2;
  const group = grouped(shownSpectra(), arrangement).find(g => g.some(s => s.id === spectrum.id)) ?? [spectrum];
  const view = seen[group[0]?.id ?? spectrum.id] ?? null;
  // What the highest line fills on the stage at the usual magnification: of this one first, then of the others.
  const fills =
    frameOf(spectrum.id)?.querySelector("[data-fills]")?.getAttribute("data-fills")?.split(" ").map(Number) ?? [];
  // On the stage all of them follow the magnification of the one the tools act on.
  const gain = (place: number) => (level[spectrum.id] ?? 1) * (fills[place] ?? 1);
  const span = (s: readonly [number, number]): [number, number] => [s[0], s[1]];
  return {
    spectrum: spectrum.id,
    region: view ? (two ? (view.y ? [span(view.y), span(view.x)] : null) : [span(view.x)]) : null,
    level: two ? (level[spectrum.id] ?? null) : null,
    gain: two ? null : gain(0),
    below: two
      ? []
      : group.filter(s => s.id !== spectrum.id).map((s, i) => ({ spectrum: s.id, at: null, gain: gain(i + 1) })),
    width: WIDTH,
    height: heightOf(spectrum.id, two),
    pixels: PIXELS,
    language: language(),
  };
}

/** Not while settings are tried out: the picture would show the spectrum without them. Not in the past either. */
export const canSavePicture = (id: string): boolean => {
  const { id: tried, touched } = useBench.getState();
  return useProject.getState().past === null && !(tried === id && touched);
};

export function savePicture(spectrum: Spectrum): Promise<void> {
  const wish = pictureOf(spectrum) as PictureWish;
  return saveExport({ what: "picture", wish }, spectrum.label, ["svg", "png"]);
}

const words = ["picture", "image", "figure", "SVG", "PNG", "Bild", "Abbildung", "export", "print"];

const actions: Action[] = [
  {
    id: "spectrum.picture",
    group: "spectra",
    name: () => tr("picture.save", { what: activeSpectrum()?.label ?? tr("picture.spectrum") }),
    get also() {
      return [...words, activeSpectrum()?.kind ?? ""];
    },
    can: () => {
      const s = activeSpectrum();
      return s !== undefined && canSavePicture(s.id);
    },
    act: () => {
      const s = activeSpectrum();
      if (s) return savePicture(s);
    },
  },
];
provideActions(actions);

export const pictureActions = (): Action[] =>
  allOf(useProject.getState().entities, "spectrum").map(s => ({
    id: `spectrum.picture.${s.id}`,
    group: "spectra" as const,
    name: () => tr("picture.save", { what: s.label }),
    also: [...words, s.kind],
    can: () => canSavePicture(s.id),
    // The menu of the system has the one for the spectrum in front.
    inMenu: false as const,
    act: () => savePicture(s),
  }));
// The one in front has an action of its own already.
provideSource(() => pictureActions().filter(a => a.id !== `spectrum.picture.${activeSpectrum()?.id}`));
