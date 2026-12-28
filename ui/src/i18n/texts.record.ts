/** Texts of the record, its search, and looking back. */
import { define } from "./define";

export const recordTexts = define({
  "record.title": { en: "Record", de: "Verlauf" },
  "record.none": {
    en: "Every step appears here and can be taken back.",
    de: "Hier erscheint jeder Schritt und lässt sich zurücknehmen.",
  },
  "record.ai": { en: "AI", de: "KI" },
  "record.you": { en: "Person", de: "Mensch" },
  "record.app": { en: "App", de: "App" },
  "record.fold": { en: "Fold the record", de: "Verlauf einklappen" },
  "record.unfold": { en: "Unfold the record", de: "Verlauf aufklappen" },
  "record.withdraw": { en: "Take back this step", de: "Diesen Schritt zurücknehmen" },
  "record.look": { en: "Show the project after this step", de: "Projekt nach diesem Schritt zeigen" },
  "record.search": { en: "Search the record", de: "Verlauf durchsuchen" },
  "record.searchText": { en: "Search steps and words", de: "Schritte und Worte suchen" },
  "record.who": { en: "By whom", de: "Von wem" },
  "record.all": { en: "By all", de: "Von allen" },
  "record.human": { en: "By people", de: "Von Menschen" },
  "record.byAi": { en: "By the AI", de: "Von der KI" },
  "record.byApp": { en: "By the app", de: "Von der App" },
  "record.about": { en: "Only about {what}", de: "Nur zu {what}" },
  "record.things": {
    en: "{n} selected things",
    de: "{n} ausgewählten Dingen",
    one: { en: "one selected thing", de: "einem ausgewählten Ding" },
  },
  "record.anything": { en: "Show steps about everything again", de: "Wieder Schritte zu allem zeigen" },
  "record.pickFirst": {
    en: "Select an atom or signal to see only its steps",
    de: "Wähle ein Atom oder Signal aus, um nur dessen Schritte zu sehen",
  },
  "record.nothingFound": { en: "No step matches.", de: "Kein Schritt passt dazu." },
  "record.earlier": {
    en: "Show {n} earlier lines",
    de: "{n} frühere Zeilen zeigen",
    one: { en: "Show 1 earlier line", de: "1 frühere Zeile zeigen" },
  },

  "past.open": { en: "Look back", de: "Zurückschauen" },
  "past.openHint": {
    en: "Look at the project step by step as it was, or play it. Nothing is changed.",
    de: "Das Projekt Schritt für Schritt ansehen, wie es war, oder abspielen. Dabei ändert sich nichts.",
  },
  "past.title": { en: "You are looking at the past", de: "Du siehst die Vergangenheit" },
  "past.start": { en: "before the first step", de: "vor dem ersten Schritt" },
  "past.step": { en: "after step {n} of {m}", de: "nach Schritt {n} von {m}" },
  "past.empty": { en: "The project is still empty.", de: "Das Projekt ist noch leer." },
  "past.slider": { en: "Step", de: "Schritt" },
  "past.first": { en: "To the beginning", de: "Zum Anfang" },
  "past.earlier": { en: "One step back", de: "Einen Schritt zurück" },
  "past.later": { en: "One step on", de: "Einen Schritt weiter" },
  "past.play": { en: "Play", de: "Abspielen" },
  "past.pause": { en: "Pause", de: "Anhalten" },
  "past.tempo": { en: "Tempo", de: "Tempo" },
  "past.slow": { en: "Slow", de: "Langsam" },
  "past.medium": { en: "Normal", de: "Normal" },
  "past.fast": { en: "Fast", de: "Schnell" },
  "past.takenBack": { en: "taken back later", de: "später zurückgenommen" },
  "past.present": { en: "Back to the present", de: "Zurück zur Gegenwart" },
  "past.fixed": {
    en: "You are looking at the past; nothing can be changed there. Go back to the present first.",
    de: "Du siehst die Vergangenheit; dort lässt sich nichts ändern. Geh zuerst zurück zur Gegenwart.",
  },
  "past.notHere": {
    en: "This follows from the result of the present and is not kept for earlier steps.",
    de: "Das folgt aus dem Ergebnis der Gegenwart und wird für frühere Schritte nicht aufgehoben.",
  },
  "past.remains": { en: "Not kept for this step", de: "Für diesen Schritt nicht aufgehoben" },
  "past.lastSearch": {
    en: "Last search in the record, after step {step}: {n} structures",
    de: "Letzte Suche im Verlauf, nach Schritt {step}: {n} Strukturen",
    one: {
      en: "Last search in the record, after step {step}: 1 structure",
      de: "Letzte Suche im Verlauf, nach Schritt {step}: 1 Struktur",
    },
  },
  "past.lastSearchOpen": {
    en: "Last search in the record, after step {step}, incomplete: at least {n} structures",
    de: "Letzte Suche im Verlauf, nach Schritt {step}, unvollständig: mindestens {n} Strukturen",
    one: {
      en: "Last search in the record, after step {step}, incomplete: at least 1 structure",
      de: "Letzte Suche im Verlauf, nach Schritt {step}, unvollständig: mindestens 1 Struktur",
    },
  },
});
