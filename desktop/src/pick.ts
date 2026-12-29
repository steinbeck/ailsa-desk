import type { OpenDialogOptions } from "electron";

/** What the page wants to have chosen. */
export type Pick = "either" | "folders" | "files";

/**
 * Only the Mac has a dialog in which files and folders can be chosen together; elsewhere "either" would silently mean folders.
 * So the page offers two ways there, and "either" is never asked for. If it is, files are the safer answer: whoever sees files
 * at least sees what is in a folder.
 */
export function pickProperties(what: unknown, platform: NodeJS.Platform): NonNullable<OpenDialogOptions["properties"]> {
  if (what === "folders") return ["openDirectory", "multiSelections"];
  if (what === "either" && platform === "darwin") return ["openFile", "openDirectory", "multiSelections"];
  return ["openFile", "multiSelections"];
}
