/** Texts of everything done with spectra: processing, referencing, signals, integrals, other spectra, import. */
import { define } from "./define";

export const spectraTexts = define({
  "tools.slice": { en: "Slice", de: "Schnitt" },
  "tools.sliceHint": {
    en: "Row and column under the pointer; click to keep them",
    de: "Zeile und Spalte unter dem Zeiger; ein Klick hält sie fest",
  },
  "slice.release": { en: "Let go of the slice", de: "Schnitt loslassen" },
  "tools.reference": { en: "Reference", de: "Referenz" },
  "tools.key": { en: "{what} ({key})", de: "{what} ({key})" },
  "tools.zoomHint": {
    en: "Drag to enlarge, double-click to go back",
    de: "Ziehen vergrößert, Doppelklick geht zurück",
  },
  "tools.peakHint": {
    en: "Click for the nearest maximum, with Shift exactly here; drag for all in the box",
    de: "Klick setzt das nächste Maximum, mit Umschalt genau hier; Ziehen wählt alle im Kasten",
  },
  "tools.referenceHint": {
    en: "Click a signal and say where it should lie",
    de: "Signal anklicken und sagen, wo es liegen soll",
  },
  "panel.open": { en: "Details", de: "Einzelheiten" },
  "panel.title": { en: "Details of {spectrum}", de: "Einzelheiten zu {spectrum}" },
  "panel.process": { en: "Processing", de: "Verarbeitung" },

  "versions.title": { en: "Version in use", de: "Verwendete Fassung" },
  "versions.vendor": { en: "From the spectrometer", de: "Vom Spektrometer" },
  "versions.own": { en: "Processed here", de: "Hier verarbeitet" },
  "versions.several": {
    en: "The folder holds {n} processed versions. The one chosen here is used everywhere.",
    de: "Der Ordner enthält {n} verarbeitete Fassungen. Die hier gewählte gilt überall.",
  },

  "process.noRaw": {
    en: "There are no raw data for this spectrum, so it cannot be processed anew.",
    de: "Zu diesem Spektrum gibt es keine Rohdaten; es lässt sich nicht neu verarbeiten.",
  },
  "process.gaps": {
    en: "Recorded with gaps (NUS). Such raw data need a reconstruction this app does not have; the processed version from the spectrometer can be used.",
    de: "Mit Lücken aufgenommen (NUS). Solche Rohdaten brauchen eine Rekonstruktion, die diese App nicht hat; die fertige Fassung vom Spektrometer lässt sich verwenden.",
  },
  "process.gapsOnly": {
    en: "Recorded with gaps (NUS). Such raw data need a reconstruction this app does not have, and the folder holds no processed version. Process it at the spectrometer and open the folder again.",
    de: "Mit Lücken aufgenommen (NUS). Solche Rohdaten brauchen eine Rekonstruktion, die diese App nicht hat, und der Ordner enthält keine fertige Fassung. Bitte am Spektrometer verarbeiten und den Ordner neu öffnen.",
  },
  "process.settings": { en: "Process raw data", de: "Rohdaten verarbeiten" },
  "process.axis": { en: "Dimension", de: "Dimension" },
  "process.window": { en: "Window", de: "Fensterfunktion" },
  "process.none": { en: "None", de: "Keine" },
  "process.exponential": { en: "Exponential", de: "Exponentiell" },
  "process.gaussian": { en: "Gaussian", de: "Gauß" },
  "process.sine": { en: "Sine bell", de: "Sinus" },
  "process.sineSquared": { en: "Squared sine bell", de: "Sinus-Quadrat" },
  "process.lb": { en: "Broadening", de: "Verbreiterung" },
  "process.gb": { en: "Maximum at", de: "Maximum bei" },
  "process.ssb": { en: "Shift π /", de: "Versatz π /" },
  "process.signal": {
    en: "Recorded signal over {seconds} s, weighted, and the window",
    de: "Aufgenommenes Signal über {seconds} s, gewichtet, und das Fenster",
  },
  "process.size": { en: "Points", de: "Punkte" },
  "process.measured": { en: "{n} points were measured.", de: "Gemessen wurden {n} Punkte." },
  "process.phase": { en: "Phase", de: "Phase" },
  "process.auto": { en: "Automatic", de: "Automatisch" },
  "process.dial": {
    en: "Drag sideways to turn; with Ctrl or Cmd ten times finer",
    de: "Seitwärts ziehen zum Drehen; mit Strg oder Cmd zehnmal feiner",
  },
  "process.pivot": { en: "Pivot", de: "Pivot" },
  "process.pivotTop": { en: "At the largest signal", de: "Ans größte Signal" },
  "process.magnitude": { en: "Magnitude, without phase", de: "Betrag, ohne Phase" },
  "process.magnitudeOnly": {
    en: "Recorded without telling the sign of frequencies: only the magnitude makes sense, and it has no phase.",
    de: "Ohne Unterscheidung der Vorzeichen aufgenommen: Sinnvoll ist nur der Betrag, und der hat keine Phase.",
  },
  "process.baseline": { en: "Baseline", de: "Basislinie" },
  "process.polynomial": { en: "Polynomial", de: "Polynom" },
  "process.smooth": { en: "Smooth curve", de: "Glatte Kurve" },
  "process.order": { en: "Order", de: "Grad" },
  "process.stiffness": { en: "Stiffness 10^", de: "Steifheit 10^" },
  "process.usual": { en: "Usual settings", de: "Übliche Werte" },
  "process.discard": { en: "Discard", de: "Verwerfen" },
  "process.preview": { en: "Preview", de: "Vorschau" },
  "process.untouched": { en: "The raw data stay as they are.", de: "Die Rohdaten bleiben, wie sie sind." },
  "process.noLines": {
    en: "Choose the slice tool and click strong signals far apart; their lines appear here.",
    de: "Wähle das Schnitt-Werkzeug und klicke weit auseinanderliegende starke Signale an; ihre Linien erscheinen hier.",
  },
  "process.dropLine": { en: "Remove the line at {at} ppm", de: "Linie bei {at} ppm entfernen" },

  "reference.title": { en: "Reference", de: "Referenzieren" },
  "reference.lies": { en: "{axis} {at} ppm is", de: "{axis} {at} ppm ist" },
  "reference.should": { en: "Shift it should have, {axis}", de: "Verschiebung, die es haben soll, {axis}" },
  "reference.linked": { en: "All spectra with this nucleus follow", de: "Alle Spektren mit diesem Kern folgen" },
  "reference.do": { en: "Set", de: "Setzen" },
  "reference.now": { en: "Moved by {by} ppm ({basis})", de: "Um {by} ppm verschoben ({basis})" },
  "reference.back": { en: "As measured", de: "Wie gemessen" },
});
