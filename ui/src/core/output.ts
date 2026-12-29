/** Everything that leaves the app: asks for a name, then the core writes the file, or the window prints it. */
import type { Cleaned } from "../generated/Cleaned";
import type { Export } from "../generated/Export";
import type { Report } from "../generated/Report";
import type { Text } from "../generated/Text";
import { language, said, tr } from "../i18n";
import { type Action, provideActions } from "./actionList";
import { nameOf, useCandidates } from "./candidates";
import { request } from "./client";
import { useFromFile } from "./fromFile";
import { attempt, complain, tell } from "./notice";
import { useProject } from "./project";
import { openDialog } from "./stage";
import { shell } from "./transport";

const fileName = (path: string): string => path.split(/[\\/]/).at(-1) ?? path;

/** The title of the project and what the file holds, without signs that file names cannot have. */
function suggested(name: string): string {
  const project = useProject.getState().entities.get("project");
  const title = project?.type === "project" ? project.title.trim() : "";
  return `${title ? `${title} ` : ""}${name}`.replace(/[\\/:*?"<>|]/g, "-");
}

const saved = (path: string): void => tell(tr("export.saved", { name: fileName(path) }));

/** Where several formats are possible, the ending the user chooses decides. */
export async function saveExport(what: Export, name: string, endings: string[]): Promise<void> {
  const path = await shell.saveAs(`${suggested(name)}.${endings[0]}`, endings);
  if (!path) return;
  const answer = await attempt(request<Text | null>("export", { path, export: what }).then(note => ({ note })));
  if (!answer) return;
  // What a file does not hold, or that there are later entries, is said when it is written, not when somebody misses it.
  if (answer.note) tell(`${tr("export.saved", { name: fileName(path) })}. ${said(answer.note)}`);
  else saved(path);
}

/** North America prints on Letter. */
const paper = (): "a4" | "letter" => (/-(US|CA|MX)$/.test(navigator.language) ? "letter" : "a4");

async function savePdf(): Promise<void> {
  if (!shell.savePdf) {
    // In a browser during development there is no window to print from.
    await saveHtml();
    return;
  }
  const answer = await attempt(request<{ html: string }>("report.html", { language: language(), paper: paper() }));
  if (!answer) return;
  try {
    const path = await shell.savePdf(answer.html, `${suggested(tr("export.fileReport"))}.pdf`);
    if (path) saved(path);
  } catch (error) {
    // Electron puts the name of its channel before the reason.
    const why = String(error).replace(/^Error: Error invoking remote method '[^']*': (Error: )?/, "");
    complain(tr("export.pdfFailed", { why }));
  }
}

const saveHtml = (): Promise<void> =>
  saveExport({ what: "report", language: language(), paper: paper() }, tr("export.fileReport"), ["html"]);

/** The structure the report speaks of: the proposed one, otherwise the first of the list. */
async function reported(): Promise<string | null> {
  const report = await attempt(request<Report>("report"));
  return report?.structure ? nameOf(report.structure) : null;
}

async function saveClean(): Promise<void> {
  // The title of the project often names the compound, so it is not suggested here.
  const path = await shell.saveAs(`${tr("export.fileClean")}.ailsadesk`, ["ailsadesk"]);
  if (!path) return;
  const cleaned = await attempt(request<Cleaned>("project.save_clean", { path }));
  if (cleaned) tell([tr("export.saved", { name: fileName(path) }), ...cleaned.remaining.map(said)].join(" "));
}

/** While the window shows an earlier step nothing is saved: the file would hold the present. */
const isOpen = () => useProject.getState().status === "open" && useProject.getState().past === null;
const hasStructure = () => isOpen() && (useCandidates.getState().list?.items.length ?? 0) > 0;
/** A project that began with a record has a structure before anything was searched. */
const hasRecord = () => hasStructure() || (isOpen() && useFromFile.getState().file !== null);

const actions: Action[] = [
  {
    id: "report.pdf",
    group: "case",
    name: () => tr("export.pdf"),
    also: ["print", "drucken", "export", "Bericht", "report"],
    can: isOpen,
    act: savePdf,
  },
  {
    id: "report.journal",
    group: "case",
    name: () => tr("export.journal"),
    also: ["supporting information", "SI", "ACS", "RSC", "Wiley", "J. Nat. Prod.", "experimental"],
    can: isOpen,
    act: () => openDialog("journal"),
  },
  {
    id: "report.html",
    group: "case",
    name: () => tr("export.html"),
    can: isOpen,
    act: saveHtml,
  },
  {
    id: "report.shifts",
    group: "case",
    name: () => tr("export.shifts"),
    also: ["Excel", "table", "Tabelle", "assignment", "Zuordnung"],
    can: isOpen,
    act: () => saveExport({ what: "shifts" }, tr("export.fileShifts"), ["csv"]),
  },
  {
    id: "report.structure",
    group: "case",
    name: () => tr("export.structure"),
    also: ["molfile", "mol", "ChemDraw"],
    can: hasStructure,
    act: async () => {
      const key = await reported();
      if (key) await saveExport({ what: "structures", key }, tr("export.fileStructure"), ["sdf", "smi"]);
    },
  },
  {
    id: "report.structures",
    group: "case",
    name: () => tr("export.structures"),
    can: hasStructure,
    act: () => saveExport({ what: "structures", key: null }, tr("export.fileStructures"), ["sdf", "smi"]),
  },
  {
    id: "report.nmredata",
    group: "case",
    name: () => tr("export.nmredata"),
    also: ["nmrXiv", "repository", "Repositorium"],
    can: hasRecord,
    act: () => saveExport({ what: "nmredata", key: null }, tr("export.fileNmredata"), ["sdf"]),
  },
  {
    id: "report.drawing",
    group: "case",
    name: () => tr("export.drawing"),
    can: hasStructure,
    act: () => saveExport({ what: "structure", key: null }, tr("export.fileStructure"), ["svg", "png"]),
  },
  {
    id: "project.save_clean",
    group: "file",
    name: () => tr("export.clean"),
    also: ["anonymise", "anonymisieren", "share", "weitergeben", "Titel entfernen"],
    can: isOpen,
    act: saveClean,
  },
];
provideActions(actions);
