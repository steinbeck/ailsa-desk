/** What can be done with spectra, for the common list of actions: found by the names of TopSpin and Mnova as well. */
import { type Action, provideActions, provideSource } from "../core/actionList";
import { run } from "../core/client";
import { attempt } from "../core/notice";
import { allOf, useProject } from "../core/project";
import { goTo } from "../core/stage";
import type { Spectrum } from "../generated/Spectrum";
import { type Key, tr } from "../i18n";
import { lookAtAll, openPanel, type Panel, setTool, show, type Tool, useViews } from "./views";

const spectra = () => allOf(useProject.getState().entities, "spectrum");

/** The spectrum worked on last, else the last one on the stage. */
function active(): Spectrum | undefined {
  const { active: touched, shown } = useViews.getState();
  const id = touched && shown.includes(touched) ? touched : shown.at(-1);
  return spectra().find(s => s.id === id);
}
const is = (dimensions: 1 | 2) => active()?.axes.length === dimensions;
const some = () => active() !== undefined;

const tool = (id: Tool, keys: string, also: string[], can: () => boolean = some): Action => ({
  id: `tool.${id}`,
  group: "spectra",
  name: () => tr("action.tool", { what: tr(`tools.${id}` as Key) }),
  keys,
  scope: "spectrum",
  also,
  can,
  on: () => useViews.getState().tool === id,
  act: () => {
    goTo("spectra");
    setTool(id);
  },
});

const panel = (id: string, name: Key, to: Panel, also: string[]): Action => ({
  id,
  group: "spectra",
  name: () => tr(name),
  also,
  can: some,
  act: () => {
    goTo("spectra");
    openPanel(to);
  },
});

/** Asks the core to do something with the spectrum on the stage. */
const command = (
  id: string,
  name: Key,
  also: string[],
  can: () => boolean,
  work: (s: Spectrum) => unknown,
): Action => ({
  id,
  group: "spectra",
  name: () => tr(name),
  also,
  can,
  act: () => {
    const spectrum = active();
    if (!spectrum) return;
    goTo("spectra");
    return work(spectrum);
  },
});

provideActions([
  tool("zoom", "Escape", ["vergrößern", "enlarge"]),
  tool("peak", "K", [".pp", "pick", "Peaks setzen", "peak picking by hand"]),
  tool("integral", "I", [".int", "integrate", "integrieren", "range"], () => is(1)),
  tool("multiplet", "J", ["coupling constant", "Kopplungskonstante", "splitting"], () => is(1)),
  tool("slice", "S", ["row", "column", "trace", "Zeile", "Spalte", "projection", "rsr", "rsc"], () => is(2)),
  tool("reference", "R", [".cal", "sref", "calibrate", "kalibrieren", "TMS", "referencing"]),
  tool("assign", "A", ["annotate", "zuordnen", "assignment"]),
  {
    ...command("spectrum.all", "spectra.all", [".all", ".hz", "full spectrum", "reset zoom"], some, s =>
      lookAtAll(s.id),
    ),
    keys: "F",
    scope: "spectrum",
  },
  command("peaks.pick", "action.pickPeaks", ["pp", "pps", "pp2d", "peak picking", "auto pick"], some, s =>
    attempt(run("peaks.pick", { spectrum: s.id, min_snr: 8 })),
  ),
  command(
    "ranges.detect",
    "action.detectRanges",
    ["int", "intser", "auto integrate", "Integrale"],
    () => is(1),
    s => {
      openPanel("integrals");
      return attempt(run("ranges.detect", { spectrum: s.id, min_snr: 8 }));
    },
  ),
  command("phase.auto", "action.autoPhase", ["apk", "apks", "apk2d", "autophase", "phase correction"], some, s => {
    openPanel("process");
    return attempt(run("spectrum.auto_phase", { spectrum: s.id }));
  }),
  panel("phase.open", "action.phase", "process", [".ph", "phase correction", "Phasenkorrektur", "PH0", "PH1", "pivot"]),
  panel("baseline.open", "action.baseline", "process", [
    "abs",
    "bas",
    "absn",
    "baseline correction",
    "Basislinienkorrektur",
  ]),
  panel("process.open", "action.process", "process", [
    "efp",
    "ft",
    "xfb",
    "em",
    "gm",
    "window function",
    "apodization",
    "apodisation",
    "zero filling",
    "LB",
    "SI",
    "Fourier",
  ]),
  panel("signals.open", "action.signals", "signals", ["peak list", "peak table", "Peakliste"]),
  panel("integrals.open", "action.integrals", "integrals", ["integral table", "multiplet table"]),
]);

/** Every spectrum by its name, so that `hsqc` finds it. */
provideSource(() =>
  spectra().map(s => ({
    id: `spectrum.${s.id}`,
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
