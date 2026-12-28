/** The few texts the shell itself needs. Everything else comes from the page. */
export type Language = "en" | "de";

const WORDS = {
  about: { en: "About Ailsa-Desk", de: "Über Ailsa-Desk" },
  services: { en: "Services", de: "Dienste" },
  hide: { en: "Hide Ailsa-Desk", de: "Ailsa-Desk ausblenden" },
  hideOthers: { en: "Hide Others", de: "Andere ausblenden" },
  unhide: { en: "Show All", de: "Alle einblenden" },
  quit: { en: "Quit Ailsa-Desk", de: "Ailsa-Desk beenden" },
  exit: { en: "Exit", de: "Beenden" },
  cut: { en: "Cut", de: "Ausschneiden" },
  copy: { en: "Copy", de: "Kopieren" },
  paste: { en: "Paste", de: "Einfügen" },
  selectAll: { en: "Select All", de: "Alles auswählen" },
  recent: { en: "Open Recent", de: "Benutzte Dokumente" },
  clearRecent: { en: "Clear Menu", de: "Einträge löschen" },
  zoomIn: { en: "Larger Text", de: "Größere Schrift" },
  zoomOut: { en: "Smaller Text", de: "Kleinere Schrift" },
  resetZoom: { en: "Usual Text Size", de: "Übliche Schriftgröße" },
  fullscreen: { en: "Full Screen", de: "Vollbild" },
  window: { en: "Window", de: "Fenster" },
  minimize: { en: "Minimize", de: "Im Dock ablegen" },
  zoomWindow: { en: "Zoom", de: "Zoomen" },
  front: { en: "Bring All to Front", de: "Alle nach vorne bringen" },
  close: { en: "Close Window", de: "Fenster schließen" },
  save: { en: "Save", de: "Sichern" },
  spectra: { en: "Spectra and data", de: "Spektren und Daten" },
  projects: { en: "Ailsa-Desk project", de: "Ailsa-Desk-Projekt" },
  allFiles: { en: "All files", de: "Alle Dateien" },
} as const;

export type Word = keyof typeof WORDS;

export function word(name: Word, language: Language): string {
  return WORDS[name][language];
}
