/** The page of the settings on which AI services are set up. */
import { define } from "./define";

export const accessTexts = define({
  "access.lead": {
    en: "Everything in this app works without an AI. An AI works on a project only after you have agreed to it there. It then gets the formula, peak lists, pictures of the spectra, atoms, correlations, candidates and your notes. Titles, file names and comments of the data are never sent, because they often name the compound.",
    de: "Alles in dieser App geht ohne KI. Eine KI arbeitet an einem Projekt erst, wenn Du dort zugestimmt hast. Sie bekommt dann Summenformel, Signallisten, Bilder der Spektren, Atome, Korrelationen, Kandidaten und Deine Notizen. Titel, Dateinamen und Kommentare der Daten werden nie gesendet, denn sie nennen oft die Verbindung.",
  },
  "access.connections": { en: "Connections", de: "Verbindungen" },
  "access.none": {
    en: "No connection is set up. Add one to let an AI work on a project.",
    de: "Es ist keine Verbindung eingerichtet. Füge eine hinzu, damit eine KI an einem Projekt arbeiten kann.",
  },
  "access.add": { en: "Add…", de: "Hinzufügen…" },
  "access.other": { en: "Another service", de: "Anderer Dienst" },
  "access.use": { en: "Use {name} for new runs", de: "{name} für neue Läufe benutzen" },
  "access.usual": { en: "used for new runs", de: "für neue Läufe" },
  "access.unchecked": { en: "Not checked yet", de: "Noch nicht geprüft" },
  "access.checking": { en: "Checking…", de: "Wird geprüft…" },
  "access.setUp": { en: "Set up", de: "Einrichten" },
  "access.close": { en: "Close", de: "Schließen" },
  "access.check": { en: "Check connection", de: "Verbindung prüfen" },

  "access.toClaudeCode": {
    en: "The app starts the Claude Code you have installed and gives it its own tools only: no files, no terminal, no web. Data go to Anthropic with the account you use there, and the terms of that account apply. The app does not see your sign-in.",
    de: "Die App startet das Claude Code, das Du installiert hast, und gibt ihm nur ihre eigenen Werkzeuge: keine Dateien, kein Terminal, kein Web. Die Daten gehen mit dem Konto, das Du dort benutzt, an Anthropic; es gelten dessen Bedingungen. Die App bekommt Deine Anmeldung nicht zu sehen.",
  },
  "access.toClaudeApi": {
    en: "Data go to Anthropic. What is used is billed to the account the key belongs to, and the terms of that account apply.",
    de: "Die Daten gehen an Anthropic. Der Verbrauch wird dem Konto berechnet, zu dem der Schlüssel gehört; es gelten dessen Bedingungen.",
  },
  "access.toHere": {
    en: "The model runs on this computer. Data do not leave it.",
    de: "Das Modell läuft auf diesem Rechner. Die Daten verlassen ihn nicht.",
  },
  "access.toOther": {
    en: "Data go to the address below. What happens to them there is up to whoever runs the service.",
    de: "Die Daten gehen an die Adresse unten. Was dort mit ihnen geschieht, bestimmt der Betreiber des Dienstes.",
  },

  "access.key": { en: "Key", de: "Schlüssel" },
  "access.keyThere": {
    en: "Kept in the key store of the system",
    de: "Liegt im Schlüsselspeicher des Systems",
  },
  "access.keySave": { en: "Save key", de: "Schlüssel sichern" },
  "access.keyRemove": { en: "Remove key", de: "Schlüssel entfernen" },
  "access.keyHint": {
    en: "It goes into the key store of the system, never into a file or a project, and is not shown again.",
    de: "Er kommt in den Schlüsselspeicher des Systems, nie in eine Datei oder ein Projekt, und wird nicht wieder angezeigt.",
  },
  "access.keyRarely": { en: "Only if the service asks for one.", de: "Nur wenn der Dienst einen verlangt." },
  "access.keyPage": { en: "Get a key for {name}", de: "Schlüssel für {name} holen" },
  "access.address": { en: "Address", de: "Adresse" },
  "access.addressHint": {
    en: "Up to and including /v1. Leave it empty for the usual one.",
    de: "Bis einschließlich /v1. Leer lassen für die übliche.",
  },
  "access.gatewayHint": {
    en: "Only if your institution reaches Claude through an address of its own.",
    de: "Nur wenn Deine Einrichtung Claude über eine eigene Adresse erreicht.",
  },
  "access.program": { en: "Place of the program", de: "Ort des Programms" },
  "access.programHint": {
    en: "Path of claude, if it is not found by itself.",
    de: "Pfad von claude, falls es nicht von selbst gefunden wird.",
  },
  "access.name": { en: "Name", de: "Name der Verbindung" },

  "access.model": { en: "Model", de: "Modell" },
  "access.models": { en: "Show models", de: "Modelle zeigen" },
  "access.recommended": { en: "{name} (recommended)", de: "{name} (empfohlen)" },
  "access.price": {
    en: "{input} US$ per million tokens read, {output} US$ per million written. Prices of {date}.",
    de: "{input} US$ je Million gelesener Token, {output} US$ je Million geschriebener. Preise vom {date}.",
  },
  "access.effort": { en: "Thoroughness", de: "Gründlichkeit" },
  "access.effortUsual": { en: "As the service does", de: "Wie der Dienst es vorsieht" },
  "access.effortHint": {
    en: "How much the model considers before it acts. More takes longer and uses more.",
    de: "Wie viel das Modell überlegt, bevor es handelt. Mehr dauert länger und verbraucht mehr.",
  },
  "access.low": { en: "Low", de: "Gering" },
  "access.medium": { en: "Medium", de: "Mittel" },
  "access.high": { en: "High", de: "Hoch" },
  "access.xhigh": { en: "Very high", de: "Sehr hoch" },
  "access.max": { en: "Highest", de: "Höchste" },
  "access.try": { en: "Try the model", de: "Modell ausprobieren" },
  "access.tryHint": {
    en: "Two very small requests show whether it can use the tools and see pictures. Nothing of a project is sent.",
    de: "Zwei sehr kleine Anfragen zeigen, ob es die Werkzeuge bedienen und Bilder sehen kann. Vom Projekt wird nichts gesendet.",
  },
  "access.ownPrice": { en: "Enter the price", de: "Preis eintragen" },
  "access.ownPriceHint": {
    en: "This service does not say what an answer costs. With the price the app can count and keep a limit.",
    de: "Dieser Dienst sagt nicht, was eine Antwort kostet. Mit dem Preis kann die App mitzählen und eine Grenze einhalten.",
  },
  "access.priceInput": { en: "Read", de: "Gelesen" },
  "access.priceOutput": { en: "Written", de: "Geschrieben" },
  "access.perMillion": { en: "US$ per million tokens", de: "US$ je Million Token" },

  "access.remove": { en: "Remove connection…", de: "Verbindung entfernen…" },
  "access.sure": { en: "Remove {name} and its key?", de: "{name} samt Schlüssel entfernen?" },
  "access.removeNow": { en: "Remove", de: "Entfernen" },
  "access.keep": { en: "Keep", de: "Behalten" },

  "access.limits": { en: "Limits of a run", de: "Grenzen eines Laufs" },
  "access.limitsText": {
    en: "A run that reaches a limit stops and can go on once you raise it.",
    de: "Ein Lauf, der eine Grenze erreicht, hält an und lässt sich fortsetzen, sobald Du sie erhöhst.",
  },
  "access.limitUsd": { en: "Limit on the cost", de: "Grenze für die Kosten" },
  "access.limitUsdHint": {
    en: "Used where the price is known. With a plan it counts what the same use would cost at list price.",
    de: "Gilt, wo der Preis bekannt ist. Bei einem Abo zählt, was derselbe Verbrauch nach Preisliste kosten würde.",
  },
  "access.limitTokens": { en: "Limit on tokens", de: "Grenze für Token" },
  "access.limitTokensHint": {
    en: "Counts what the model has to read anew and what it writes.",
    de: "Zählt, was das Modell neu lesen muss und was es schreibt.",
  },
  "access.most": { en: "At most", de: "Höchstens" },
  "access.tokens": { en: "tokens", de: "Token" },
});
