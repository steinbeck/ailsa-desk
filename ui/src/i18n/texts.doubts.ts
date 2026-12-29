/** Texts of the view "Doubts" and of the conclusion. */
import { define } from "./define";

export const doubtTexts = define({
  "stage.doubts": { en: "Doubts", de: "Zweifel" },
  "doubts.count": {
    en: "{n} objections",
    de: "{n} Einwände",
    one: { en: "1 objection", de: "1 Einwand" },
  },
  "doubts.more": {
    en: "{n} more things to know",
    de: "{n} weitere Punkte",
    one: { en: "1 more thing to know", de: "1 weiterer Punkt" },
  },
  "doubts.some": {
    en: "{n} things to know",
    de: "{n} Punkte zum Ergebnis",
    one: { en: "1 thing to know", de: "1 Punkt zum Ergebnis" },
  },
  "doubts.nothing": {
    en: "As soon as a search has a result, this is where everything is listed that speaks against it or that it cannot say.",
    de: "Sobald eine Suche ein Ergebnis hat, steht hier alles, was dagegen spricht oder was es nicht sagen kann.",
  },
  "doubts.about": { en: "About the result", de: "Zum Ergebnis" },
  "doubts.notAConfirmation": {
    en: "This list is worked out from your entries. That something is not in it does not confirm anything.",
    de: "Diese Liste ergibt sich aus Deinen Einträgen. Dass etwas darin fehlt, bestätigt nichts.",
  },
  "doubts.objection": { en: "Objection", de: "Einwand" },
  "doubts.caution": { en: "Caution", de: "Vorsicht" },
  "doubts.note": { en: "Note", de: "Hinweis" },
  "doubts.show": { en: "Show", de: "Zeigen" },
  "doubts.tryLong": { en: "Search with long-range couplings", de: "Mit Fernkopplungen suchen" },
  "doubts.searching": { en: "Searching…", de: "Sucht…" },
  "doubts.blame": { en: "Why nothing fits", de: "Warum nichts passt" },
  "doubts.blaming": { en: "Leaving out one entry after the other…", de: "Lässt einen Eintrag nach dem anderen weg…" },
  "doubts.blameAlone": {
    en: "Without any one of these, something fits. It may be wrong or reach further than assumed:",
    de: "Ohne einen einzelnen davon passt etwas. Er kann falsch sein oder weiter reichen als angenommen:",
  },
  "doubts.blameAtom": {
    en: "Or one atom is not what was assumed. With any one of these changes something fits, and every correlation stays:",
    de: "Oder ein Atom ist nicht, was angenommen wurde. Mit jeder einzelnen dieser Änderungen passt etwas, und jede Korrelation bleibt:",
  },
  "doubts.blameAtomMore": {
    en: "and {n} ⟨further atom|further atoms⟩",
    de: "und {n} ⟨weiteres Atom|weitere Atome⟩",
  },
  "doubts.blameAtoms": {
    en: "Or two atoms are not what was assumed. With these changes something fits, and every correlation stays:",
    de: "Oder zwei Atome sind nicht, was angenommen wurde. Mit diesen Änderungen passt etwas, und jede Korrelation bleibt:",
  },
  "doubts.blameAtomsMore": {
    en: "and {n} further pairs of atoms",
    de: "und {n} weitere Paare von Atomen",
    one: { en: "and 1 further pair of atoms", de: "und 1 weiteres Paar von Atomen" },
  },
  "doubts.blameNoAtoms": {
    en: "Other hydrogens or another hybridisation of two atoms would not help; every pair was tried.",
    de: "Andere Wasserstoffzahlen oder Hybridisierungen zweier Atome würden nicht helfen; jedes Paar wurde versucht.",
  },
  "doubts.blameSomeAtoms": {
    en: "A wrong number of hydrogens or a wrong hybridisation may be the reason as well. There was no time to try every pair of atoms.",
    de: "Auch eine falsche Wasserstoffzahl oder Hybridisierung kann der Grund sein. Für jedes Paar von Atomen reichte die Zeit nicht.",
  },
  "doubts.blameMoreAtoms": {
    en: "There was no time to try every atom and every pair of atoms. There may be more of these, also simpler ones.",
    de: "Nicht jedes Atom und nicht jedes Paar von Atomen wurde geprüft; dafür reichte die Zeit nicht. Es kann weitere solche Änderungen geben, auch einfachere.",
  },
  "doubts.blameTogether": {
    en: "Only without all of a group does something fit:",
    de: "Nur ohne alle einer Gruppe passt etwas:",
  },
  "doubts.blameCore": { en: "These entries exclude each other:", de: "Diese Einträge schließen sich gegenseitig aus:" },
  "doubts.blameUnknown": {
    en: "No single entry could be made out in the time available. Hold back the weakest correlations and look again.",
    de: "In der verfügbaren Zeit ließ sich kein einzelner Eintrag ausmachen. Halte die schwächsten Korrelationen zurück und sieh noch einmal nach.",
  },
  "doubts.hold": { en: "Hold back", de: "Zurückhalten" },
  "doubts.whatIf": { en: "What if? Doubtful correlations", de: "Was wäre, wenn? Zweifelhafte Korrelationen" },
  "doubts.whatIfText": {
    en: "Structures left for each way to read a correlation. A number that suits you is no reason to choose it: look at the cross-peak first.",
    de: "So viele Strukturen bleiben je Lesart einer Korrelation. Eine Zahl, die Dir gefällt, ist kein Grund, sie zu wählen: Sieh Dir zuerst das Kreuzsignal an.",
  },
  "doubts.correlation": { en: "Correlation", de: "Korrelation" },
  "doubts.strength": { en: "Peak / noise", de: "Signal / Rauschen" },
  "doubts.usual": { en: "2–3 bonds (COSY 3)", de: "2–3 Bindungen (COSY 3)" },
  "doubts.upTo": { en: "Up to {n}", de: "Bis zu {n}" },
  "doubts.notUsed": { en: "Not used", de: "Nicht benutzt" },
  "doubts.atLeast": { en: "≥ {n}", de: "≥ {n}" },
  "doubts.now": { en: "as it is now", de: "so ist es jetzt" },
  "doubts.choose": {
    en: "Read {link} as: {reading}. {n} ⟨structure|structures⟩ would be left.",
    de: "{link} lesen als: {reading}. Übrig: {n} ⟨Struktur|Strukturen⟩.",
  },
  "doubts.noneHeld": {
    en: "No correlation is held back at the moment.",
    de: "Zurzeit ist keine Korrelation zurückgehalten.",
  },

  "conclude.open": { en: "Conclude…", de: "Schluss ziehen…" },
  "conclude.then": { en: "a structure proposed before", de: "eine früher vorgeschlagene Struktur" },
  "conclude.changed": {
    en: "Entries have changed since; it holds for the earlier ones.",
    de: "Seither wurden Einträge geändert; er gilt für die früheren.",
  },
  "conclude.title": { en: "What can be said?", de: "Was lässt sich sagen?" },
  "conclude.proposal": { en: "This structure fits best", de: "Diese Struktur passt am besten" },
  "conclude.undecided": {
    en: "Several structures fit, the data do not decide",
    de: "Mehrere Strukturen passen, die Daten entscheiden nicht",
  },
  "conclude.nothing_fits": {
    en: "No structure found fits the data",
    de: "Keine gefundene Struktur passt zu den Daten",
  },
  "conclude.not_enough_data": { en: "The data are not enough", de: "Die Daten reichen nicht aus" },
  "conclude.which": { en: "Structure", de: "Struktur" },
  "conclude.candidate": { en: "{n}. {mean} ppm  {smiles}", de: "{n}. {mean} ppm  {smiles}" },
  "conclude.support": { en: "It rests on", de: "Das stützt sich auf" },
  "conclude.still": { en: "Still open", de: "Offen bleibt" },
  "conclude.needed": {
    en: "Objections and the strongest rival are always part of the conclusion.",
    de: "Einwände und der stärkste Rivale gehören immer zum Schluss.",
  },
  "conclude.own": { en: "In your own words (optional)", de: "In eigenen Worten (freiwillig)" },
  "conclude.declare": { en: "Record conclusion", de: "Schluss festhalten" },
  "conclude.searching": { en: "Searching once more for the record…", de: "Sucht noch einmal fürs Protokoll…" },
  "conclude.noRanking": {
    en: "The candidates could not be ranked, so no conclusion can refer to them.",
    de: "Die Kandidaten ließen sich nicht ordnen, deshalb kann kein Schluss auf sie verweisen.",
  },
  "conclude.now": { en: "Your conclusion", de: "Dein Schluss" },
  "conclude.byAi": { en: "Conclusion of the AI", de: "Schluss der KI" },
  "conclude.refuted": { en: "Refuted by a second AI:", de: "Von einer zweiten KI widerlegt:" },
  "conclude.place": { en: "Candidate {n}", de: "Kandidat {n}" },
  "conclude.withdraw": { en: "Withdraw", de: "Zurückziehen" },
  "conclude.proposed": { en: "Proposed", de: "Vorgeschlagen" },
});
