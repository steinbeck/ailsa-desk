/** What the window shows apart from the case itself: the view in the middle and what lies above it. */
import { create } from "zustand";

export type View = "spectra" | "links" | "doubts" | "compare" | "report";
export type Dialog =
  | "ai"
  | "instructions"
  | "conclude"
  | "conditions"
  | "settings"
  | "about"
  | "diagnostics"
  | "search"
  | "lookup"
  | "update"
  | "journal";

interface StageState {
  view: View;
  dialog: Dialog | null;
  /** Page of the settings or conditions to open. */
  page: string | null;
  /** Article shown in the help beside the work; null: closed. */
  help: string | null;
}

export const useStage = create<StageState>(() => ({ view: "spectra", dialog: null, page: null, help: null }));

export function goTo(view: View): void {
  useStage.setState({ view });
}

export function openDialog(dialog: Dialog | null, page: string | null = null): void {
  useStage.setState({ dialog, page });
}
