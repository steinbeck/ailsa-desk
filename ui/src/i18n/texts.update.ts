/** New versions of the app. */
import { define } from "./define";

export const update = define({
  "update.title": { en: "New versions", de: "Neue Fassungen" },
  "update.question": {
    en: "Shall the app look for new versions?",
    de: "Soll die App nach neuen Fassungen sehen?",
  },
  "update.questionText": {
    en: "Once a day it then asks github.com for the number of the latest one. Nothing about you or your work is sent.",
    de: "Sie fragt dann einmal am Tag bei github.com nach der Nummer der neuesten. Über Dich und Deine Arbeit wird nichts gesendet.",
  },
  "update.yes": { en: "Yes, look for them", de: "Ja, nachsehen" },
  "update.no": { en: "No", de: "Nein" },
  "update.look": { en: "Look for a new version…", de: "Nach neuer Fassung sehen…" },
  "update.looking": { en: "Looking for a new version…", de: "Es wird nach einer neuen Fassung gesehen…" },
  "update.current": { en: "Version {version} is the latest one.", de: "Fassung {version} ist die neueste." },
  "update.offered": { en: "Version {version} is there.", de: "Fassung {version} ist da." },
  "update.offeredShort": { en: "Version {version} is there", de: "Fassung {version} ist da" },
  "update.load": { en: "Load it ({mb} MB)", de: "Laden ({mb} MB)" },
  "update.visitText": {
    en: "This copy of the app cannot replace itself. Fetch the package from the page of the release and install it as before.",
    de: "Diese Kopie der App kann sich nicht selbst ersetzen. Hol das Paket von der Seite der Veröffentlichung und installiere es wie zuvor.",
  },
  "update.visit": { en: "Open the page", de: "Seite öffnen" },
  "update.loading": { en: "Version {version} is being loaded.", de: "Fassung {version} wird geladen." },
  "update.loadingShort": { en: "New version: {part} %", de: "Neue Fassung: {part} %" },
  "update.stop": { en: "Stop", de: "Anhalten" },
  "update.ready": {
    en: "Version {version} is loaded and checked. To install it the app closes and starts again. Your project is saved.",
    de: "Fassung {version} ist geladen und geprüft. Zum Installieren schließt sich die App und startet neu. Dein Projekt ist gesichert.",
  },
  "update.readyShort": { en: "Install version {version}", de: "Fassung {version} installieren" },
  "update.install": { en: "Install and restart", de: "Installieren und neu starten" },
  "update.installing": { en: "The new version is being installed…", de: "Die neue Fassung wird installiert…" },
  "update.failedShort": { en: "Looking for new versions failed…", de: "Suche nach neuen Fassungen gescheitert…" },
  "update.failed.unreachable": {
    en: "The page of the releases could not be reached.",
    de: "Die Seite der Veröffentlichungen war nicht zu erreichen.",
  },
  "update.failed.untrusted": {
    en: "The new version does not carry the signature of this project. It is not used.",
    de: "Die neue Fassung trägt nicht die Signatur dieses Projekts. Sie wird nicht verwendet.",
  },
  "update.failed.damaged": {
    en: "The loaded package is damaged or was changed. It is not used.",
    de: "Das geladene Paket ist beschädigt oder wurde verändert. Es wird nicht verwendet.",
  },
  "update.failed.install": {
    en: "The new version could not be installed. The one you have goes on as before.",
    de: "Die neue Fassung ließ sich nicht installieren. Die bisherige läuft weiter wie zuvor.",
  },
  "update.reason": { en: "Reason: {why}.", de: "Grund: {why}." },
  "update.again": { en: "Try again", de: "Noch einmal versuchen" },
});
