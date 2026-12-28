/** Texts about what a result rests on: a structure of one's own, rounds, stability, what separates candidates. */
import { define } from "./define";

export const insightTexts = define({
  "idea.title": { en: "Your own idea", de: "Deine Vermutung" },
  "idea.action": { en: "Test a structure of your own", de: "Eigene Vermutung prüfen" },
  "idea.placeholder": { en: "Structure as SMILES or InChI", de: "Struktur als SMILES oder InChI" },
  "idea.draw": { en: "Draw", de: "Zeichnen" },
  "idea.write": { en: "Write", de: "Schreiben" },
  "idea.drawnBelow": { en: "Drawn below", de: "Unten gezeichnet" },
  "idea.test": { en: "Test", de: "Prüfen" },
  "idea.testing": { en: "Testing…", de: "Prüft…" },
  "idea.away": { en: "Clear", de: "Leeren" },
  "idea.name": { en: "Your idea", de: "Deine Vermutung" },
  "idea.place": {
    en: "It is among the candidates, on place {n} of {m}.",
    de: "Sie ist unter den Kandidaten, auf Platz {n} von {m}.",
  },
  "idea.among": { en: "It is one of the {m} candidates.", de: "Sie ist einer der {m} Kandidaten." },
  "idea.fits": {
    en: "It satisfies all entries. There is no complete list of candidates to find it in.",
    de: "Sie erfüllt alle Einträge. Eine vollständige Kandidatenliste, in der sie stehen könnte, gibt es noch nicht.",
  },
  "idea.excluded": {
    en: "It is not among the candidates. {n} entries stand against it:",
    de: "Sie ist nicht unter den Kandidaten. {n} Einträge sprechen dagegen:",
    one: {
      en: "It is not among the candidates. One entry stands against it:",
      de: "Sie ist nicht unter den Kandidaten. Ein Eintrag spricht dagegen:",
    },
  },
  "idea.otherAtoms": {
    en: "It is made of other atoms than this substance:",
    de: "Sie besteht aus anderen Atomen als diese Substanz:",
  },
  "idea.unknown": {
    en: "In the time available it could not be settled whether it satisfies the entries.",
    de: "In der verfügbaren Zeit ließ sich nicht klären, ob sie die Einträge erfüllt.",
  },
  "idea.or": {
    en: "Or, with the signals assigned in another way:",
    de: "Oder, wenn die Signale anders zugeordnet sind:",
  },
  "idea.either": {
    en: "Either the structure is wrong or an entry is. Look at the signal before you change one.",
    de: "Entweder ist die Struktur falsch oder ein Eintrag. Sieh Dir das Signal an, bevor Du einen änderst.",
  },
  "idea.notShortest": {
    en: "At least {n} entries stand against it. The time was not enough to find the shortest list.",
    de: "Mindestens {n} Einträge sprechen dagegen. Für die kürzeste Liste reichte die Zeit nicht.",
  },
  "idea.spans": { en: "spans {n} bonds here, allowed: {allowed}", de: "hier {n} Bindungen, erlaubt: {allowed}" },
  "idea.noProton": { en: "no atom here carries the proton", de: "hier trägt kein Atom das Proton" },
  "idea.signal": { en: "Show signal", de: "Signal zeigen" },
  "idea.shifts": {
    en: "Mean deviation from the ¹³C shifts {mean} ppm; the first candidate has {first} ppm.",
    de: "Mittlere Abweichung von den ¹³C-Verschiebungen {mean} ppm; der erste Kandidat hat {first} ppm.",
  },
  "idea.better": {
    en: "It fits the ¹³C shifts better than every candidate: {mean} ppm on average, the lowest value among them is {lowest} ppm. That speaks for doubting the entries above.",
    de: "Sie passt besser zu den ¹³C-Verschiebungen als jeder Kandidat: im Mittel {mean} ppm, der kleinste Wert unter ihnen ist {lowest} ppm. Das spricht dafür, die Einträge oben anzuzweifeln.",
  },
});
