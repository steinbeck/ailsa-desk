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
  "action.pickPeaks": { en: "Pick signals above 8 × noise", de: "Signale ab 8 × Rauschen auswählen" },
  "action.detectRanges": { en: "Find and integrate signals", de: "Signale finden und integrieren" },
  "action.dark": { en: "Dark appearance", de: "Dunkles Erscheinungsbild" },
  "action.formula": { en: "Enter molecular formula", de: "Summenformel eingeben" },
  "action.link.used": { en: "Use selected correlation", de: "Ausgewählte Korrelation verwenden" },
  "action.link.held": { en: "Hold back selected correlation", de: "Ausgewählte Korrelation zurückhalten" },
  "action.link.rejected": { en: "Reject selected correlation", de: "Ausgewählte Korrelation verwerfen" },
  "action.liveSearch": { en: "Search after every change", de: "Nach jeder Änderung suchen" },
  "action.searchNow": { en: "Search now", de: "Jetzt suchen" },

  "bond.add": { en: "Bond the two atoms", de: "Beide Atome verbinden" },
  "bond.remove": { en: "Remove this bond", de: "Diese Bindung entfernen" },

  "search.title": { en: "Search actions", de: "Handlungen suchen" },
  "search.field": { en: "What do you want to do?", de: "Was möchtest Du tun?" },
  "search.none": {
    en: "Nothing with this name. Names from other programs work too, for example “apk” or “peak picking”.",
    de: "Nichts mit diesem Namen. Auch Namen aus anderen Programmen gehen, zum Beispiel „apk“ oder „peak picking“.",
  },
  "search.notNow": { en: "not possible now", de: "jetzt nicht möglich" },
  "search.isOn": { en: "on", de: "an" },

  "report.notYet": {
    en: "This version cannot write reports yet.",
    de: "Diese Fassung kann noch keine Berichte schreiben.",
  },
  "remains.off": { en: "Not searched", de: "Nicht gesucht" },
  "remains.offText": {
    en: "The search after every change is switched off.",
    de: "Die Suche nach jeder Änderung ist ausgeschaltet.",
  },

  "columns.left": { en: "Show atoms", de: "Atome zeigen" },
  "columns.right": { en: "Show what remains and the record", de: "Ergebnis und Verlauf zeigen" },
  "columns.leftWidth": { en: "Width of the atom column", de: "Breite der Atomspalte" },
  "columns.rightWidth": { en: "Width of the right column", de: "Breite der rechten Spalte" },

  "settings.open": { en: "Settings…", de: "Einstellungen…" },
  "settings.title": { en: "Settings", de: "Einstellungen" },
  "settings.pages": { en: "Pages of the settings", de: "Seiten der Einstellungen" },
  "settings.general": { en: "General", de: "Allgemein" },
  "settings.search": { en: "Search for structures", de: "Struktursuche" },
  "settings.keys": { en: "Mouse and keys", de: "Maus und Tasten" },
  "settings.ai": { en: "AI access", de: "KI-Zugänge" },
  "settings.updates": { en: "Updates", de: "Aktualisierungen" },
  "settings.language": { en: "Language", de: "Sprache" },
  "settings.likeSystem": { en: "Like the system", de: "Wie das System" },
  "settings.likeWindow": { en: "Like the window", de: "Wie das Fenster" },
  "settings.appearance": { en: "Appearance", de: "Erscheinungsbild" },
  "settings.light": { en: "Light", de: "Hell" },
  "settings.dark": { en: "Dark", de: "Dunkel" },
  "settings.spectraAppearance": { en: "Area of the spectra", de: "Fläche der Spektren" },
  "settings.spectraAppearanceHint": {
    en: "Pictures and reports are always on white.",
    de: "Bilder und Berichte sind immer auf Weiß.",
  },
  "settings.live": { en: "While you work", de: "Während der Arbeit" },
  "settings.liveHint": {
    en: "The number of structures that still fit is counted again in the background after every step.",
    de: "Die Zahl der Strukturen, die noch passen, wird nach jedem Schritt im Hintergrund neu bestimmt.",
  },
  "settings.liveSeconds": { en: "Stop after", de: "Beenden nach" },
  "settings.liveSolutions": { en: "Stop at this many structures", de: "Beenden bei so vielen Strukturen" },
  "settings.fullSearch": { en: "Full search in new projects", de: "Vollständige Suche in neuen Projekten" },
  "settings.fullSearchHint": {
    en: "Open projects keep their limits. A search that reaches one says so and never counts as complete.",
    de: "Geöffnete Projekte behalten ihre Grenzen. Eine Suche, die eine erreicht, sagt das und gilt nie als vollständig.",
  },
  "settings.seconds": { en: "Time limit", de: "Zeitgrenze" },
  "settings.solutions": { en: "Most solutions", de: "Höchstzahl der Lösungen" },
  "settings.combinations": { en: "Most combinations", de: "Höchstzahl der Kombinationen" },
  "settings.combinationsHint": {
    en: "Hydrogens and hybridisations left open are searched one combination after another.",
    de: "Offene Wasserstoffzahlen und Hybridisierungen werden Kombination für Kombination durchsucht.",
  },
  "settings.wheel": { en: "Mouse wheel over a spectrum", de: "Mausrad über einem Spektrum" },
  "settings.wheelLevel": { en: "Intensity", de: "Intensität" },
  "settings.wheelZoom": { en: "Zoom", de: "Zoom" },
  "settings.wheelLevelHint": {
    en: "Changes intensity (1D) or contour level (2D), as in Mnova, TopSpin and NMRium. With Ctrl or Cmd it zooms.",
    de: "Ändert Intensität (1D) oder Höhenlinien (2D), wie in Mnova, TopSpin und NMRium. Mit Strg oder Cmd zoomt es.",
  },
  "settings.wheelZoomHint": {
    en: "Zooms at the pointer, as in CcpNmr. With Shift it changes intensity or contour level.",
    de: "Zoomt am Zeiger, wie in CcpNmr. Mit Umschalt ändert es Intensität oder Höhenlinien.",
  },
  "settings.letterKeys": { en: "Single letters as keys", de: "Einzelne Buchstaben als Tasten" },
  "settings.letterKeysHint": {
    en: "They work only while a spectrum or the table of correlations has the focus. Switch them off if you use speech input.",
    de: "Sie wirken nur, solange ein Spektrum oder die Korrelationstabelle den Fokus hat. Schalte sie bei Spracheingabe aus.",
  },
  "settings.aiText": {
    en: "Everything in this app works without an AI. Access to an AI service can be set up here in a later version.",
    de: "Alles in dieser App geht ohne KI. Zugänge zu KI-Diensten lassen sich hier in einer späteren Fassung einrichten.",
  },
  "settings.updatesCheck": {
    en: "Look for a new version at the start",
    de: "Beim Start nach einer neuen Fassung sehen",
  },
  "settings.updatesHint": {
    en: "Only the version number is requested. Nothing is installed before you agree.",
    de: "Abgefragt wird nur die Versionsnummer. Installiert wird nichts, bevor Du zustimmst.",
  },

  "keys.title": { en: "Keys", de: "Tasten" },
  "keys.how": {
    en: "Choose a key and press the new one. Delete switches it off, Esc leaves it as it is.",
    de: "Wähle eine Taste aus und drücke die neue. Entf schaltet sie aus, Esc lässt sie, wie sie ist.",
  },
  "keys.none": { en: "none", de: "keine" },
  "keys.press": { en: "Press a key…", de: "Taste drücken…" },
  "keys.change": { en: "Key for “{what}”: {key}. Change", de: "Taste für „{what}“: {key}. Ändern" },
  "keys.reset": { en: "Reset", de: "Zurücksetzen" },
  "keys.resetOne": { en: "Reset the key for “{what}”", de: "Taste für „{what}“ zurücksetzen" },
  "keys.taken": { en: "{key} already means “{what}”.", de: "{key} steht schon für „{what}“." },
  "keys.needsModifier": {
    en: "In the whole window a letter needs Ctrl, Cmd or Alt, or it would act while you write.",
    de: "Im ganzen Fenster braucht ein Buchstabe Strg, Cmd oder Alt, sonst wirkt er beim Schreiben.",
  },
  "keys.scope.spectrum": { en: "in a spectrum", de: "im Spektrum" },
  "keys.scope.correlation": { en: "in the table of correlations", de: "in der Korrelationstabelle" },

  "about.title": { en: "About and licences", de: "Über und Lizenzen" },
  "about.lsd": {
    en: "The structures in this app are found by LSD (Logic for Structure Determination) by Jean-Marc Nuzillard, CNRS and University of Reims. LSD is free software under the GNU General Public License, version 2 or later. It runs unchanged as a program of its own, and its source code comes with every release. If you publish a structure found with this app, please cite LSD.",
    de: "Die Strukturen in dieser App findet LSD (Logic for Structure Determination) von Jean-Marc Nuzillard, CNRS und Universität Reims. LSD ist freie Software unter der GNU General Public License, Version 2 oder später. Es läuft unverändert als eigenes Programm, und sein Quelltext liegt jeder Ausgabe bei. Wenn Du eine mit dieser App gefundene Struktur veröffentlichst, zitiere bitte LSD.",
  },
  "about.app": {
    en: "Free software under the MIT licence, for chemists who want to see why a structure fits and what speaks against it.",
    de: "Freie Software unter der MIT-Lizenz, für Chemikerinnen und Chemiker, die sehen wollen, warum eine Struktur passt und was gegen sie spricht.",
  },
  "about.others": { en: "Everything else", de: "Alles andere" },
  "about.chemistry": {
    en: "Molecules are handled by RDKit, ¹³C shifts are predicted by shiftpred, trained on nmrshiftdb2 and NMRexp. Isomers of small formulas are counted by Surge.",
    de: "Mit Molekülen rechnet RDKit, ¹³C-Verschiebungen sagt shiftpred vorher, trainiert mit nmrshiftdb2 und NMRexp. Isomere kleiner Formeln zählt Surge.",
  },
  "about.example": {
    en: "The example is data set S3041 of nmrXiv (doi:10.57992/nmrxiv.p232.s3041), CC-BY-4.0.",
    de: "Das Beispiel ist der Datensatz S3041 aus nmrXiv (doi:10.57992/nmrxiv.p232.s3041), CC-BY-4.0.",
  },
  "about.noList": {
    en: "The full list of components is made when the app is packed and is missing in this development version.",
    de: "Die vollständige Liste der Bestandteile entsteht beim Packen der App und fehlt in dieser Entwicklungsfassung.",
  },
  "about.search": { en: "Search {n} components", de: "{n} Bestandteile durchsuchen" },

  "diagnostics.title": { en: "Diagnostic report", de: "Diagnosebericht" },
  "diagnostics.text": {
    en: "Copy this text if you report a problem. It is meant to hold no paths, no names of samples and no keys; please read it before you pass it on. Nothing is sent from here.",
    de: "Kopiere diesen Text, wenn Du ein Problem meldest. Er soll keine Pfade, keine Probennamen und keine Schlüssel enthalten; lies ihn bitte, bevor Du ihn weitergibst. Von hier wird nichts verschickt.",
  },
  "diagnostics.copy": { en: "Copy", de: "Kopieren" },
  "diagnostics.copied": { en: "Copied", de: "Kopiert" },
  "diagnostics.issues": { en: "Known problems on GitHub", de: "Bekannte Probleme auf GitHub" },

  "fault.text": {
    en: "This part of the window failed. Your work is saved.",
    de: "Dieser Teil des Fensters ist ausgefallen. Deine Arbeit ist gesichert.",
  },
  "fault.again": { en: "Try again", de: "Noch einmal versuchen" },

  "help.title": { en: "Help", de: "Hilfe" },
  "help.here": { en: "Help for this place", de: "Hilfe zu dieser Stelle" },
  "help.search": { en: "Search help and terms", de: "Hilfe und Begriffe durchsuchen" },
  "help.close": { en: "Close help", de: "Hilfe schließen" },
  "help.all": { en: "All articles", de: "Alle Artikel" },
  "help.nothing": { en: "Nothing found for this.", de: "Dazu gibt es nichts." },
  "help.glossary": { en: "Glossary", de: "Glossar" },

  "recent.title": { en: "Recent projects", de: "Zuletzt geöffnet" },
  "recent.unnamed": { en: "Without formula", de: "Ohne Summenformel" },
  "recent.interrupted": { en: "The app ended unexpectedly.", de: "Die App wurde unerwartet beendet." },
  "recent.interruptedText": {
    en: "“{what}” is saved up to the last step: {last}.",
    de: "„{what}“ ist bis zum letzten Schritt gesichert: {last}.",
  },
  "recent.continue": { en: "Continue where it stopped", de: "Dort weiterarbeiten" },
  "recent.missing": { en: "file not found", de: "Datei nicht gefunden" },
  "recent.unsaved": { en: "Not named yet, kept in the app", de: "Noch ohne Namen, in der App aufbewahrt" },
  "recent.delete": { en: "Delete “{what}”", de: "„{what}“ löschen" },
  "recent.deleteText": {
    en: "This project exists only here. Deleting it cannot be undone.",
    de: "Dieses Projekt gibt es nur hier. Das Löschen lässt sich nicht rückgängig machen.",
  },
  "recent.deleteDo": { en: "Delete", de: "Löschen" },
  cancel: { en: "Cancel", de: "Abbrechen" },
  "recent.forget": { en: "Take “{what}” off this list", de: "„{what}“ von dieser Liste nehmen" },
  "recent.forgetHint": { en: "Take off this list; the file stays", de: "Von der Liste nehmen; die Datei bleibt" },
});
