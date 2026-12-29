/** Tells the shell what the title bar names. How it looks there is the matter of each system. */
import { useEffect, useState } from "react";
import type { Saved } from "../generated/Saved";
import { useT } from "../i18n";
import { useProject } from "./project";
import { type OpenDocument, shell } from "./transport";

/** The core saves after a second and a half without a step. A mark that comes and goes with each step would tell nothing. */
const PATIENCE = 3000;

export function openDocument(
  saved: Saved | null,
  empty: boolean,
  waited: boolean,
  untitled: string,
): OpenDocument | null {
  if (!saved || (empty && !saved.name)) return null;
  // All steps are kept in the app, but there is no file of the person yet.
  if (!saved.name) return { name: untitled, path: null, unsaved: true };
  return {
    name: saved.name.replace(/\.ailsadesk$/i, ""),
    path: saved.path,
    unsaved: !saved.up_to_date && (waited || saved.problem !== null),
  };
}

export function useTitle(): void {
  const t = useT();
  const saved = useProject(s => s.saved);
  const empty = useProject(s => s.steps.length === 0);
  const behind = saved?.up_to_date === false;
  const [waited, setWaited] = useState(false);
  useEffect(() => {
    if (!behind) return;
    const later = setTimeout(() => setWaited(true), PATIENCE);
    return () => {
      clearTimeout(later);
      setWaited(false);
    };
  }, [behind]);
  const document = openDocument(saved, empty, waited, t("save.untitled"));
  // One string instead of three values that may be missing: the effect runs when any of them changes, and only then.
  const told = JSON.stringify(document);
  useEffect(() => shell.setDocument?.(JSON.parse(told)), [told]);
}
