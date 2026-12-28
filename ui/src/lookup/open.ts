/** Opening the window for known compounds. It works with and without a project. */
import { create } from "zustand";

export const useLookupWindow = create<{ open: boolean }>(() => ({ open: false }));

export function openLookup(): void {
  useLookupWindow.setState({ open: true });
}

export function closeLookup(): void {
  useLookupWindow.setState({ open: false });
}
