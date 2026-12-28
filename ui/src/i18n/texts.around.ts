/** Settings, help, search for actions, start screen, diagnostics: everything around the work itself. */
import { define } from "./define";

export const around = define({
  "menu.file": { en: "File", de: "Ablage" },
  "menu.edit": { en: "Edit", de: "Bearbeiten" },
  "menu.view": { en: "View", de: "Darstellung" },
  "menu.spectra": { en: "Spectra", de: "Spektren" },
  "menu.case": { en: "Elucidation", de: "Aufklärung" },
  "menu.tools": { en: "Tools", de: "Werkzeuge" },
  "menu.help": { en: "Help", de: "Hilfe" },

  "action.newProject": { en: "New project", de: "Neues Projekt" },
  "action.example": { en: "Open the example", de: "Beispiel öffnen" },
  "action.save": { en: "Save", de: "Sichern" },
  "action.saved": {
    en: "Saved. The app also does this by itself after each step.",
    de: "Gesichert. Die App macht das nach jedem Schritt auch von selbst.",
  },
  "action.saveCopy": { en: "Save a copy…", de: "Kopie sichern…" },
  "action.closeProject": { en: "Close project", de: "Projekt schließen" },
  "action.selectNothing": { en: "Clear selection", de: "Auswahl aufheben" },
  "action.show": { en: "Show {what}", de: "{what} zeigen" },
  "action.dark": { en: "Dark appearance", de: "Dunkles Erscheinungsbild" },
  "action.formula": { en: "Enter molecular formula", de: "Summenformel eingeben" },
  "action.link.used": { en: "Use selected correlation", de: "Ausgewählte Korrelation verwenden" },
  "action.link.held": { en: "Hold back selected correlation", de: "Ausgewählte Korrelation zurückhalten" },
  "action.link.rejected": { en: "Reject selected correlation", de: "Ausgewählte Korrelation verwerfen" },
  "action.liveSearch": { en: "Search after every change", de: "Nach jeder Änderung suchen" },
  "action.searchNow": { en: "Search now", de: "Jetzt suchen" },

  "search.title": { en: "Search actions", de: "Handlungen suchen" },
  "search.field": { en: "What do you want to do?", de: "Was möchtest Du tun?" },
  "search.none": {
    en: "Nothing with this name. Names from other programs work too, for example “apk” or “peak picking”.",
    de: "Nichts mit diesem Namen. Auch Namen aus anderen Programmen gehen, zum Beispiel „apk“ oder „peak picking“.",
  },
  "search.notNow": { en: "not possible now", de: "jetzt nicht möglich" },
  "search.isOn": { en: "on", de: "an" },

  "remains.off": { en: "Not searched", de: "Nicht gesucht" },
  "remains.offText": {
    en: "The search after every change is switched off.",
    de: "Die Suche nach jeder Änderung ist ausgeschaltet.",
  },
});
