/** The search for known compounds and its database. */
import { define } from "./define";

export const lookup = define({
  "lookup.open": { en: "Search known compounds…", de: "Bekannte Verbindungen suchen…" },
  "lookup.title": { en: "Search known compounds", de: "Bekannte Verbindungen suchen" },
  "lookup.what": {
    en: "Compares your ¹³C signals with the shifts of 1.1 million known compounds. It finds only what is already described, and it proves no structure.",
    de: "Vergleicht Deine ¹³C-Signale mit den Verschiebungen von 1,1 Millionen bekannten Verbindungen. Gefunden wird nur, was schon beschrieben ist, und bewiesen wird damit keine Struktur.",
  },
  "lookup.apart": {
    en: "This is not part of the elucidation. Nothing found here goes into your project; it only notes that you looked. An AI has no access.",
    de: "Das gehört nicht zur Strukturaufklärung. Nichts davon kommt in Dein Projekt, es vermerkt nur, dass Du nachgesehen hast. Eine KI hat keinen Zugang.",
  },

  "lookup.signals": { en: "¹³C signals in ppm", de: "¹³C-Signale in ppm" },
  "lookup.signalsHint": {
    en: "e.g. 128.4 (CH), 55.3 (CH3), 20.1",
    de: "z. B. 128.4 (CH), 55.3 (CH3), 20.1",
  },
  "lookup.signalsRead": {
    en: "{n} signals",
    de: "{n} Signale",
    one: { en: "1 signal", de: "1 Signal" },
  },
  "lookup.signalsWithHydrogens": { en: "hydrogens given for {n}", de: "Wasserstoffe bei {n} angegeben" },
  "lookup.unread": { en: "Not understood: {what}", de: "Nicht verstanden: {what}" },
  "lookup.fromProject": { en: "Take from the project", de: "Aus dem Projekt nehmen" },
  "lookup.formula": { en: "Molecular formula", de: "Summenformel" },
  "lookup.formulaHint": {
    en: "Leave it empty to compare all compounds.",
    de: "Lass sie leer, um alle Verbindungen zu vergleichen.",
  },
  "lookup.tolerance": { en: "Tolerance", de: "Toleranz" },
  "lookup.toleranceUsual": { en: "By region", de: "Nach Bereich" },
  "lookup.toleranceFixed": { en: "Fixed", de: "Fest" },
  "lookup.toleranceUsualHint": {
    en: "0.8 ppm below 80 ppm, 1.0 below 100, 1.2 below 160, 1.5 above",
    de: "0.8 ppm unter 80 ppm, 1.0 unter 100, 1.2 unter 160, 1.5 darüber",
  },
  "lookup.tolerancePpm": { en: "Tolerance in ppm", de: "Toleranz in ppm" },
  "lookup.search": { en: "Search", de: "Suchen" },
  "lookup.searching": { en: "Searching…", de: "Suche läuft…" },
  "lookup.before": {
    en: "The results appear here, line by line.",
    de: "Hier erscheinen die Ergebnisse, Linie für Linie.",
  },

  "lookup.compared": {
    en: "{n} compounds compared",
    de: "{n} Verbindungen verglichen",
    one: { en: "1 compound compared", de: "1 Verbindung verglichen" },
  },
  "lookup.comparedFormula": {
    en: "{n} compounds with {formula} compared",
    de: "{n} Verbindungen mit {formula} verglichen",
    one: { en: "1 compound with {formula} compared", de: "1 Verbindung mit {formula} verglichen" },
  },
  "lookup.withoutShifts": {
    en: "{n} more have no shifts in the database.",
    de: "Zu {n} weiteren hat die Datenbank keine Verschiebungen.",
    one: {
      en: "One more has no shifts in the database.",
      de: "Zu einer weiteren hat die Datenbank keine Verschiebungen.",
    },
  },
  "lookup.best": {
    en: "The best {n} constitutions are shown.",
    de: "Gezeigt werden die besten {n} Konstitutionen.",
    one: { en: "Only the best constitution is shown.", de: "Gezeigt wird nur die beste Konstitution." },
  },
  "lookup.noFormula": {
    en: "The database has no compound with {formula}. That does not mean yours is new.",
    de: "Die Datenbank enthält keine Verbindung mit {formula}. Das heißt nicht, dass Deine neu ist.",
  },
  "lookup.nothing": {
    en: "No compound has a shift near any of these signals.",
    de: "Keine Verbindung hat eine Verschiebung in der Nähe dieser Signale.",
  },
  "lookup.poor": {
    en: "None explains more than {n} of {m} ⟨signal|signals⟩. Your compound is probably not in the database.",
    de: "Keine erklärt mehr als {n} von {m} ⟨Signal|Signalen⟩. Deine Verbindung ist vermutlich nicht in der Datenbank.",
  },
  "lookup.predictedNote": {
    en: "Predicted shifts are off by about 1 ppm on average, so related compounds often fit equally well.",
    de: "Vorhergesagte Verschiebungen liegen im Mittel um etwa 1 ppm daneben. Verwandte Verbindungen passen deshalb oft gleich gut.",
  },
  "lookup.noted": {
    en: "Your project notes that you looked, not what you found.",
    de: "Dein Projekt vermerkt, dass Du nachgesehen hast, nicht was Du gefunden hast.",
  },
  "lookup.results": { en: "Compounds", de: "Verbindungen" },
  "lookup.fit": { en: "{n} of {m} ⟨signal|signals⟩", de: "{n} von {m} ⟨Signal|Signalen⟩" },
  "lookup.mean": { en: "{mean} ppm mean deviation", de: "{mean} ppm mittlere Abweichung" },
  "lookup.largest": { en: "largest {largest} ppm", de: "größte {largest} ppm" },
  "lookup.unseen": {
    en: "{n} shifts without a signal",
    de: "{n} Verschiebungen ohne Signal",
    one: { en: "1 shift without a signal", de: "1 Verschiebung ohne Signal" },
  },
  "lookup.more": {
    en: "{n} more entries",
    de: "{n} weitere Einträge",
    one: { en: "1 more entry", de: "1 weiterer Eintrag" },
  },
  "lookup.moreNames": {
    en: "Further entries with this constitution, mostly stereoisomers: {names}",
    de: "Weitere Einträge mit dieser Konstitution, meist Stereoisomere: {names}",
  },
  "lookup.meanShort": { en: "mean {mean} ppm", de: "Ø {mean} ppm" },
  "lookup.measured": { en: "measured", de: "gemessen" },
  "lookup.predicted": { en: "predicted", de: "vorhergesagt" },
  "lookup.measuredLong": { en: "Measured shifts, from nmrshiftdb2", de: "Gemessene Verschiebungen aus nmrshiftdb2" },
  "lookup.predictedLong": {
    en: "Shifts predicted with {predictor}, structure from COCONUT",
    de: "Mit {predictor} vorhergesagte Verschiebungen, Struktur aus COCONUT",
  },
  "lookup.unnamed": { en: "No name given", de: "Ohne Namen" },
  "lookup.openCoconut": { en: "Open in COCONUT", de: "In COCONUT öffnen" },
  "lookup.structure": { en: "Structure of {name}", de: "Struktur von {name}" },
  "lookup.constitution": {
    en: "Drawn without stereochemistry; ¹³C shifts of this kind cannot tell it.",
    de: "Ohne Stereochemie gezeichnet; aus solchen ¹³C-Verschiebungen geht sie nicht hervor.",
  },
  "lookup.fromInchi": {
    en: "Drawn from the InChI, because the entry has no other structure. It may show another tautomer or other charges.",
    de: "Aus dem InChI gezeichnet, weil der Eintrag keine andere Struktur enthält. Tautomer und Ladungen können abweichen.",
  },
  "lookup.lines": { en: "Line by line", de: "Linie für Linie" },
  "lookup.signal": { en: "Signal", de: "Signal" },
  "lookup.compound": { en: "Compound", de: "Verbindung" },
  "lookup.difference": { en: "Difference", de: "Differenz" },
  "lookup.noShift": { en: "nothing within {n} ppm", de: "nichts innerhalb von {n} ppm" },
  "lookup.noSignal": { en: "no signal", de: "kein Signal" },
  "lookup.unsure": {
    en: "{n} of its {m} predicted shifts rest on few similar surroundings.",
    de: "{n} ihrer {m} vorhergesagten Verschiebungen beruhen auf wenigen ähnlichen Umgebungen.",
    one: {
      en: "{n} of its {m} predicted shifts rests on few similar surroundings.",
      de: "{n} ihrer {m} vorhergesagten Verschiebungen beruht auf wenigen ähnlichen Umgebungen.",
    },
  },
  "lookup.otherHydrogens": { en: "other number of hydrogens", de: "andere Zahl von Wasserstoffen" },
  "lookup.sticks": {
    en: "Your signals above, the shifts of the compound below",
    de: "Oben Deine Signale, unten die Verschiebungen der Verbindung",
  },

  "lookup.absent": {
    en: "The database is not on this computer yet",
    de: "Die Datenbank ist noch nicht auf diesem Rechner",
  },
  "lookup.coming": { en: "The database is being fetched", de: "Die Datenbank wird geholt" },
  "lookup.absentText": {
    en: "It holds {coconut} natural products from COCONUT 2.0 with predicted shifts and {measured} compounds from nmrshiftdb2 with measured shifts.",
    de: "Sie enthält {coconut} Naturstoffe aus COCONUT 2.0 mit vorhergesagten und {measured} Verbindungen aus nmrshiftdb2 mit gemessenen Verschiebungen.",
  },
  "lookup.download": { en: "Download {size}", de: "{size} herunterladen" },
  "lookup.continue": { en: "Continue", de: "Weitermachen" },
  "lookup.useFile": { en: "Use a file I have…", de: "Vorhandene Datei verwenden…" },
  "lookup.useFileHint": {
    en: "ailsa-derep.db or ailsa-derep.db.zip, for computers without a network",
    de: "ailsa-derep.db oder ailsa-derep.db.zip, für Rechner ohne Netz",
  },
  "lookup.size": { en: "Download", de: "Download" },
  "lookup.sizeText": { en: "{size} from {host}", de: "{size} von {host}" },
  "lookup.room": { en: "On the disk", de: "Auf dem Datenträger" },
  "lookup.roomText": {
    en: "{size} afterwards; {needed} must be free now.",
    de: "danach {size}; jetzt müssen {needed} frei sein.",
  },
  "lookup.free": { en: "{free} are free.", de: "Frei sind {free}." },
  "lookup.notEnough": { en: "Only {free} are free.", de: "Frei sind nur {free}." },
  "lookup.sent": { en: "What is sent", de: "Was gesendet wird" },
  "lookup.sentText": {
    en: "The request for the file. Nothing about you or your data. Searching works without a network.",
    de: "Nur die Anfrage nach der Datei, nichts über Dich oder Deine Daten. Gesucht wird ohne Netz.",
  },
  "lookup.part": { en: "{held} of {size} are here", de: "{held} von {size} sind da" },
  "lookup.pause": { en: "Pause", de: "Anhalten" },
  "lookup.discard": { en: "Delete what has arrived", de: "Angekommenes löschen" },
  "lookup.downloading": { en: "Downloading", de: "Wird heruntergeladen" },
  "lookup.checking": { en: "Comparing the checksum", de: "Prüfsumme wird verglichen" },
  "lookup.unpacking": { en: "Unpacking", de: "Wird entpackt" },
  "lookup.preparing": { en: "Preparing the search", de: "Suche wird vorbereitet" },
  "lookup.progress": { en: "{done} of {total}", de: "{done} von {total}" },
  "lookup.speed": { en: "{speed} per second", de: "{speed} pro Sekunde" },
  "lookup.minutes": {
    en: "about {n} minutes left",
    de: "noch etwa {n} Minuten",
    one: { en: "about a minute left", de: "noch etwa eine Minute" },
  },
  "lookup.closing": {
    en: "You can close this window; the work goes on. If the app ends, what has arrived is kept, and you can continue here.",
    de: "Du kannst dieses Fenster schließen, die Arbeit geht weiter. Endet die App, bleibt erhalten, was angekommen ist, und Du kannst hier weitermachen.",
  },

  "lookup.about": { en: "About the data", de: "Über die Daten" },
  "lookup.aboutCoconut": {
    en: "{release}: {n} natural products, free of rights (CC0). Their shifts are predicted with {predictor}, not measured. Chandrasekhar et al., Nucleic Acids Res. 2025, 53, D634.",
    de: "{release}: {n} Naturstoffe, frei von Rechten (CC0). Ihre Verschiebungen sind mit {predictor} vorhergesagt, nicht gemessen. Chandrasekhar et al., Nucleic Acids Res. 2025, 53, D634.",
  },
  "lookup.aboutNmrshiftdb": {
    en: "{n} compounds with measured shifts. Contains information from nmrshiftdb2 (www.nmrshiftdb.org), which is made available here under the nmrshiftdb2 Database License.",
    de: "{n} Verbindungen mit gemessenen Verschiebungen. Enthält Daten aus nmrshiftdb2 (www.nmrshiftdb.org), die hier unter der nmrshiftdb2 Database License bereitstehen.",
  },
  "lookup.aboutMade": {
    en: "{name}, put together by the project AILSA, doi:{doi}.",
    de: "{name}, zusammengestellt vom Projekt AILSA, doi:{doi}.",
  },
  "lookup.licence": { en: "Read the licence", de: "Lizenz lesen" },
  "lookup.source": { en: "Open the source", de: "Quelle öffnen" },
  "lookup.where": { en: "Your file: {file}", de: "Deine Datei: {file}" },
  "lookup.takes": { en: "It takes {size} on this computer.", de: "Sie belegt {size} auf diesem Rechner." },
  "lookup.remove": { en: "Delete the database", de: "Datenbank löschen" },
  "lookup.forget": { en: "Stop using this file", de: "Datei nicht mehr verwenden" },
  "lookup.removeSure": { en: "Delete it now", de: "Jetzt löschen" },
  "lookup.removeText": {
    en: "You can download it again at any time.",
    de: "Du kannst sie jederzeit wieder herunterladen.",
  },
});
