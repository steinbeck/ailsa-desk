/** Programs from outside that use the tools of the app. */
import { define } from "./define";

export const outsideTexts = define({
  "outside.title": { en: "Programs from outside", de: "Programme von außen" },
  "outside.allow": {
    en: "Other programs on this computer may ask to use the tools of this app",
    de: "Andere Programme auf diesem Rechner dürfen fragen, ob sie die Werkzeuge dieser App benutzen können",
  },
  "outside.allowHint": {
    en: "For example Claude Code in a terminal, or Claude Desktop (Model Context Protocol). You are asked in each project. Such a program has an AI and tools of its own, which this app does not see, so its steps are marked as not isolated.",
    de: "Zum Beispiel Claude Code im Terminal oder Claude Desktop (Model Context Protocol). Du wirst in jedem Projekt gefragt. Ein solches Programm hat eine eigene KI und eigene Werkzeuge, die diese App nicht sieht; deshalb werden seine Schritte als nicht isoliert gekennzeichnet.",
  },
  "outside.claudeCode": {
    en: "Claude Code: enter this once in a terminal",
    de: "Claude Code: einmal in einem Terminal eingeben",
  },
  "outside.claudeDesktop": {
    en: "Claude Desktop and others: add this to their settings",
    de: "Claude Desktop und andere: dies in deren Einstellungen eintragen",
  },
  "outside.copy": { en: "Copy", de: "Kopieren" },
  "outside.copied": { en: "Copied", de: "Kopiert" },
  "outside.admit": { en: "Allow in this project", de: "In diesem Projekt erlauben" },
  "outside.decline": { en: "Don’t allow", de: "Nicht erlauben" },
  "outside.who": { en: "{name}, not isolated", de: "{name}, nicht isoliert" },
});
