/** What a person prefers, on this computer and for all projects. Nothing here belongs to a case. */
import { create } from "zustand";

export interface Preferences {
  /** Single letters choose tools while a spectrum has the focus (WCAG 2.1.4 asks for a way to switch this off). */
  singleKeys: boolean;
  /** `usual`: the wheel changes intensity or contour level. `ccpnmr`: it zooms, with Shift it changes the level. */
  wheel: "usual" | "ccpnmr";
}

const usual: Preferences = { singleKeys: true, wheel: "usual" };
const PLACE = "preferences";

function saved(): Partial<Preferences> {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(PLACE) ?? "{}");
    return typeof value === "object" && value !== null ? value : {};
  } catch {
    return {};
  }
}

export const usePreferences = create<Preferences>(() => ({ ...usual, ...saved() }));

export function prefer(changes: Partial<Preferences>): void {
  usePreferences.setState(changes);
  localStorage.setItem(PLACE, JSON.stringify(usePreferences.getState()));
}
