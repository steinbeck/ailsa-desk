/** What can be done in the window as a whole. Other areas add theirs with `provideActions`, e.g. the spectra. */

import { columnsNow, toggleSide } from "../around/layout";
import type { LinkStatus } from "../generated/LinkStatus";
import { openHelp } from "../help/state";
import { said, tr } from "../i18n";
import { joinName, joinPicked, pickedPair } from "../panels/Bonds";
import { beginTour, resumeTour } from "../tour/state";
import { type Action, provideActions } from "./actionList";
import {
  oneDialog,
  openExample,
  openFiles,
  openName,
  openProject,
  openSpectra,
  save,
  saveAs,
  saveCopy,
} from "./actions";
import { request, run } from "./client";
import { chosenLinks, judge } from "./links";
import { attempt } from "./notice";
import { lookBack, toPresent } from "./past";
import { setPreferences, usePreferences } from "./preferences";
import { allOf, useProject } from "./project";
import { pickNothing, useSelection } from "./selection";
import { goTo, openDialog, useStage, type View } from "./stage";
import { shell } from "./transport";
import { openUpdate } from "./updates";

const inPresent = () => useProject.getState().past === null;
const isOpen = () => useProject.getState().status === "open";
const atoms = () => allOf(useProject.getState().entities, "atom");

/** Names under which people look for the way to single files. */
const FILES = ["file", "Datei", "zip", "jcamp", "jdx", "jdf", "mzml"];

const file: Action[] = [
  {
    id: "spectra.open",
    group: "file",
    name: openName,
    keys: "Mod+O",
    also: [
      "import",
      "importieren",
      "load data",
      "Daten laden",
      "Ordner",
      "folder",
      "re",
      ".open",
      "Spektren",
      "spectra",
    ].concat(oneDialog ? FILES : []),
    can: inPresent,
    act: openSpectra,
  },
  ...(oneDialog
    ? []
    : [
        {
          id: "spectra.files",
          group: "file" as const,
          name: () => tr("start.openFiles"),
          keys: "Mod+I",
          also: ["import", "importieren", "load data", "Daten laden", "Spektren", "spectra", ...FILES],
          can: inPresent,
          act: openFiles,
        },
      ]),
  {
    id: "project.open",
    group: "file",
    name: () => tr("start.openProject"),
    keys: "Mod+Shift+O",
    act: openProject,
  },
  {
    id: "project.new",
    group: "file",
    name: () => tr("action.newProject"),
    keys: "Mod+N",
    also: ["empty", "leer"],
    act: () => attempt(request("project.new")),
  },
  {
    id: "example.open",
    group: "file",
    name: () => tr("action.example"),
    also: ["demo", "sample data", "Beispieldaten"],
    act: openExample,
  },
  {
    id: "project.save",
    group: "file",
    name: () => tr("action.save"),
    keys: "Mod+S",
    can: isOpen,
    inMenu: false,
    act: save,
  },
  {
    id: "project.save_as",
    group: "file",
    name: () => tr("save.as"),
    keys: "Mod+Shift+S",
    also: ["name", "Namen geben", "speichern unter", "umbenennen", "rename"],
    can: isOpen,
    act: saveAs,
  },
  {
    id: "project.save_copy",
    group: "file",
    name: () => tr("action.saveCopy"),
    also: ["export project", "backup", "Sicherung", "wrpa", "weitergeben"],
    can: isOpen,
    act: saveCopy,
  },
  {
    id: "project.close",
    group: "file",
    name: () => tr("action.closeProject"),
    also: ["start screen", "Startseite"],
    can: isOpen,
    act: () => attempt(request("project.close")),
  },
];

const edit: Action[] = [
  {
    id: "undo",
    group: "edit",
    name: () => {
      const what = useProject.getState().undo;
      return what ? tr("undoWhat", { what: said(what) }) : tr("undo");
    },
    keys: "Mod+Z",
    can: () => useProject.getState().undo !== null,
    act: () => attempt(request("undo")),
  },
  {
    id: "redo",
    group: "edit",
    name: () => {
      const what = useProject.getState().redo;
      return what ? tr("redoWhat", { what: said(what) }) : tr("redo");
    },
    keys: "Mod+Shift+Z Mod+Y",
    can: () => useProject.getState().redo !== null,
    act: () => attempt(request("redo")),
  },
  {
    id: "select.nothing",
    group: "edit",
    name: () => tr("action.selectNothing"),
    can: () => useSelection.getState().picked.size > 0,
    act: pickNothing,
  },
];

const view = (id: View, digit: number, also: string[] = []): Action => ({
  id: `view.${id}`,
  group: "view",
  name: () => tr("action.show", { what: tr(`stage.${id}`) }),
  keys: `Mod+${digit}`,
  also,
  can: isOpen,
  on: () => useStage.getState().view === id,
  act: () => goTo(id),
});

const views: Action[] = [
  view("spectra", 1),
  view("links", 2, ["cross table", "Kreuztabelle", "HMBC", "COSY", "correlation table"]),
  view("doubts", 3, ["objections", "what if", "Einwände", "contradiction", "Widerspruch"]),
  view("compare", 4, ["candidates", "Kandidaten", "deviation"]),
  view("report", 5, ["supporting information", "export", "PDF"]),
  {
    id: "record.look_back",
    group: "view",
    name: () => tr("past.open"),
    also: ["history", "replay", "playback", "abspielen", "Verlauf", "Vergangenheit", "earlier state"],
    can: () => useProject.getState().steps.length > 0,
    on: () => useProject.getState().past !== null,
    act: () => {
      const { past, steps } = useProject.getState();
      if (past === null) lookBack(steps.length);
      else toPresent();
    },
  },
  {
    id: "column.left",
    group: "view",
    name: () => tr("columns.left"),
    keys: "Mod+B",
    also: ["sidebar", "Seitenleiste", "atoms", "fold", "einklappen"],
    can: isOpen,
    on: () => columnsNow().open.left,
    act: () => toggleSide("left"),
  },
  {
    id: "column.right",
    group: "view",
    name: () => tr("columns.right"),
    keys: "Mod+Shift+B",
    also: ["sidebar", "Seitenleiste", "record", "Verlauf", "candidates", "fold", "einklappen"],
    can: isOpen,
    on: () => columnsNow().open.right,
    act: () => toggleSide("right"),
  },
  {
    id: "appearance.dark",
    group: "view",
    name: () => tr("action.dark"),
    also: ["dark mode", "night", "hell", "light mode"],
    on: () => usePreferences.getState().appearance === "dark",
    act: () => {
      const dark = usePreferences.getState().appearance === "dark";
      return setPreferences({ appearance: dark ? "light" : "dark" });
    },
  },
  {
    id: "language.en",
    group: "view",
    name: () => "English",
    also: ["language", "Sprache", "Englisch"],
    on: () => document.documentElement.lang === "en",
    inMenu: false,
    act: () => setPreferences({ language: "en" }),
  },
  {
    id: "language.de",
    group: "view",
    name: () => "Deutsch",
    also: ["language", "Sprache", "German"],
    on: () => document.documentElement.lang === "de",
    inMenu: false,
    act: () => setPreferences({ language: "de" }),
  },
];

/** Correlations that are chosen, also by their cross-peak in a spectrum. */
const pickedLinks = () => chosenLinks(useSelection.getState().picked, useProject.getState().entities);

const setLink = (status: LinkStatus, keys: string, also: string[]): Action => ({
  id: `link.${status}`,
  group: "case",
  name: () => tr(`action.link.${status}`),
  keys,
  scope: "correlation",
  also,
  can: () => pickedLinks().length > 0,
  act: () => judge(pickedLinks(), status),
});

const work: Action[] = [
  {
    id: "ai.start",
    group: "case",
    name: () => tr("ai.open"),
    also: [
      "AI",
      "KI",
      "assistant",
      "autonomous",
      "automatic elucidation",
      "withdraw agreement",
      "Zustimmung zurücknehmen",
    ],
    can: isOpen,
    act: () => openDialog("ai"),
  },
  {
    id: "ai.instructions",
    group: "case",
    name: () => tr("ai.instructionsOpen"),
    also: ["prompt", "strategy", "Strategie", "Prompt", "AI", "KI"],
    can: () => true,
    act: () => openDialog("instructions"),
  },
  {
    id: "formula.enter",
    group: "case",
    name: () => tr("action.formula"),
    also: ["molecular formula", "Summenformel", "elemental composition"],
    can: isOpen,
    act: () => document.querySelector<HTMLInputElement>(".formula")?.focus(),
  },
  {
    id: "atoms.propose",
    group: "case",
    name: () => tr("guide.atomsDo"),
    also: ["DEPT", "HSQC", "multiplicity", "hybridisation", "MULT"],
    can: () => isOpen() && atoms().length === 0,
    act: () => attempt(run("atoms.propose", {})),
  },
  {
    id: "bond.join",
    group: "case",
    name: joinName,
    also: ["bond", "Bindung", "connect", "BOND", "verbinden"],
    can: () => pickedPair() !== null,
    act: joinPicked,
  },
  setLink("used", "U", ["accept", "benutzen"]),
  setLink("held", "H", ["doubt", "Zweifel", "ignore", "zurückstellen"]),
  setLink("rejected", "X", ["artefact", "Artefakt", "delete", "löschen"]),
  {
    id: "conditions.rules",
    group: "case",
    name: () => tr("action.rules"),
    also: ["conditions", "Bedingungen", "PROP", "BOND", "LIST", "neighbour", "Nachbar", "constraint", "Randbedingung"],
    can: isOpen,
    act: () => openDialog("conditions", "rules"),
  },
  {
    id: "conditions.fragments",
    group: "case",
    name: () => tr("action.fragments"),
    also: [
      "substructure",
      "Teilstruktur",
      "SMILES",
      "SMARTS",
      "skeleton",
      "Skelett",
      "terpene",
      "Terpen",
      "draw",
      "zeichnen",
      "GOODLIST",
      "BADLIST",
      "DEFF",
      "FEXP",
    ],
    can: isOpen,
    act: () => openDialog("conditions", "fragments"),
  },
  {
    id: "conditions.search",
    group: "case",
    name: () => tr("action.engine"),
    also: [
      "Surge",
      "LSD",
      "ELIM",
      "Bredt",
      "ring",
      "Ringe",
      "isomers",
      "Isomere",
      "long-range",
      "Fernkopplung",
      "limit",
    ],
    can: isOpen,
    act: () => openDialog("conditions", "search"),
  },
  {
    id: "conditions.input",
    group: "case",
    name: () => tr("action.lsdInput"),
    also: ["LSD file", "LSD-Datei", "expert", "Experte", "MULT", "HMBC", "export LSD"],
    can: isOpen,
    act: () => openDialog("conditions", "input"),
  },
  {
    id: "input.back",
    group: "case",
    name: () => tr("action.lsdBack"),
    can: () => useProject.getState().live?.state.is === "by_hand",
    act: () => attempt(run("search.set_manual_lsd", { text: "" })),
  },
  {
    id: "search.start",
    group: "case",
    name: () => tr("action.searchStart"),
    also: ["LSD", "Surge", "run", "generate structures", "solve", "record", "round", "Runde", "festhalten", "snapshot"],
    can: () => atoms().length > 0,
    act: () => attempt(run("search.start", { long_range: null })),
  },
  {
    id: "search.follow",
    group: "case",
    name: () => tr("action.liveSearch"),
    also: ["live", "LSD", "background"],
    on: () => usePreferences.getState().live.on,
    act: () => setPreferences({ live: { on: !usePreferences.getState().live.on } }),
  },
  {
    id: "search.now",
    group: "case",
    name: () => tr("action.searchNow"),
    also: ["LSD", "run", "generate structures", "Strukturen erzeugen", "solve"],
    can: () => atoms().length > 0 && !usePreferences.getState().live.on,
    act: () => attempt(request("live.once")),
  },
  {
    id: "idea.test",
    group: "case",
    name: () => tr("idea.action"),
    also: ["SMILES", "InChI", "hypothesis", "Hypothese", "check structure", "Struktur prüfen", "propose"],
    can: () => atoms().length > 0,
    act: () => {
      goTo("compare");
      requestAnimationFrame(() => document.querySelector<HTMLInputElement>(".idea-field")?.focus());
    },
  },
  {
    id: "conclude",
    group: "case",
    name: () => tr("conclude.open"),
    also: ["result", "Ergebnis", "claim", "Fazit", "conclusion"],
    can: () => useProject.getState().live?.state.is === "done",
    act: () => openDialog("conclude"),
  },
];

const help: Action[] = [
  {
    id: "help",
    group: "help",
    name: () => tr("help.here"),
    keys: "F1 ?",
    also: ["manual", "Handbuch", "documentation", "Anleitung"],
    act: () => openHelp(),
  },
  {
    id: "help.glossary",
    group: "help",
    name: () => tr("help.glossary"),
    also: ["terms", "Begriffe", "definition"],
    act: () => openHelp("glossary"),
  },
  {
    id: "tour.start",
    group: "help",
    name: () => tr("tour.start"),
    also: ["tutorial", "introduction", "Einführung", "learn", "first steps", "erste Schritte"],
    act: beginTour,
  },
  {
    id: "tour.resume",
    group: "help",
    name: () => tr("tour.resume"),
    also: ["tutorial"],
    can: () => usePreferences.getState().tour.step !== null,
    act: resumeTour,
  },
  {
    id: "actions.search",
    group: "help",
    name: () => tr("search.title"),
    keys: "Mod+K Mod+Shift+P",
    also: ["command palette", "Befehle"],
    act: () => openDialog("search"),
  },
  {
    id: "settings",
    group: "help",
    name: () => tr("settings.open"),
    keys: "Mod+,",
    also: ["preferences", "options", "Optionen", "Voreinstellungen", "language", "Sprache"],
    act: () => openDialog("settings"),
  },
  {
    id: "keys",
    group: "help",
    name: () => tr("settings.keys"),
    also: ["shortcuts", "Kürzel", "mouse wheel", "Mausrad", "Tastenkürzel", "keyboard"],
    act: () => openDialog("settings", "keys"),
  },
  {
    id: "diagnostics",
    group: "help",
    name: () => tr("diagnostics.title"),
    also: ["bug", "problem", "error", "Fehler melden", "report a problem", "version"],
    act: () => openDialog("diagnostics"),
  },
  {
    id: "update.look",
    group: "help",
    name: () => tr("update.look"),
    also: ["update", "upgrade", "Aktualisierung", "neue Version"],
    can: () => shell.updates !== undefined,
    act: openUpdate,
  },
  {
    id: "about",
    group: "help",
    name: () => tr("about.title"),
    also: ["LSD", "Nuzillard", "credits", "license", "Lizenz", "version", "cite", "zitieren"],
    act: () => openDialog("about"),
  },
];

/** What works on the case works on the present one. */
const now = (action: Action): Action => ({ ...action, can: () => inPresent() && (action.can?.() ?? true) });

provideActions([...file, ...edit, ...views, ...work.map(now), ...help]);
