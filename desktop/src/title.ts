/**
 * The title bar names the open project the way each system does it: the Mac shows the name with the icon of the file, which
 * leads to its folder, and a dot in the red button; Windows and Linux show the name before that of the app, with an asterisk.
 */
import { isAbsolute } from "node:path";
import type { OpenDocument } from "../../ui/src/core/transport.ts";

const APP = "Ailsa-Desk";
const LONGEST = 200;

export interface Titled {
  title: string;
  /** For the Mac: the file behind the icon in the title bar, or nothing. */
  file: string;
  edited: boolean;
}

/** What comes from the page is checked here; anything else than a document gives the name of the app alone. */
export function titled(document: unknown, platform: string): Titled {
  const { name, path, unsaved } = (document ?? {}) as Partial<Record<keyof OpenDocument, unknown>>;
  if (typeof name !== "string") return { title: APP, file: "", edited: false };
  // A name of a file may hold line breaks and signs that turn the direction of what follows.
  const shown = name.replace(/[\p{Cc}\p{Bidi_Control}]+/gu, " ").trim();
  const short = [...shown].length > LONGEST ? `${[...shown].slice(0, LONGEST).join("")}…` : shown;
  if (!short) return { title: APP, file: "", edited: false };
  const edited = unsaved === true;
  if (platform !== "darwin") return { title: `${edited ? "*" : ""}${short} – ${APP}`, file: "", edited };
  return { title: short, file: typeof path === "string" && isAbsolute(path) ? path : "", edited };
}
