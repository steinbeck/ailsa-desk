/**
 * Keys as text: `Mod+Shift+Z`, `K`, `F1`. `Mod` is Cmd on the Mac and Ctrl elsewhere. Several keys for the same thing are
 * separated by a space; the first is the one shown.
 */
import { shell } from "./transport";

const mac = shell.platform === "darwin";

export interface KeyPress {
  key: string;
  code?: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

function keyName(e: KeyPress): string {
  // With Alt the Mac writes another letter; the place of the key still says which one was meant.
  if (e.altKey && e.code?.startsWith("Key")) return e.code.slice(3);
  if ((e.altKey || e.shiftKey) && e.code?.startsWith("Digit")) return e.code.slice(5);
  if (e.key === " ") return "Space";
  return e.key.length === 1 ? e.key.toUpperCase() : e.key;
}

const isLetterOrDigit = (name: string) => /^[\p{L}\d]$/u.test(name);

/** The text for a key pressed, or null while only Shift, Ctrl and the like are held. */
export function keyOfPress(e: KeyPress): string | null {
  if (["Shift", "Control", "Alt", "Meta", "Dead", "Process", "Unidentified"].includes(e.key)) return null;
  const name = keyName(e);
  const parts: string[] = [];
  if (mac ? e.metaKey : e.ctrlKey) parts.push("Mod");
  if (mac && e.ctrlKey) parts.push("Ctrl");
  if (!mac && e.metaKey) parts.push("Meta");
  if (e.altKey) parts.push("Alt");
  // `?` and `+` need Shift on some keyboards and not on others: there the sign itself counts.
  if (e.shiftKey && (isLetterOrDigit(name) || name.length > 1)) parts.push("Shift");
  return [...parts, name].join("+");
}

/** Splits at the plus signs between the parts, not at the key `+` itself. */
function partsOf(key: string): string[] {
  return key.endsWith("+") ? [...key.slice(0, -1).split("+").filter(Boolean), "+"] : key.split("+");
}

export function matches(keys: string, e: KeyPress): boolean {
  const pressed = keyOfPress(e);
  return pressed !== null && keys.split(" ").includes(pressed);
}

/** Single keys without Cmd, Ctrl or Alt: they must not fire while somebody writes, and can be switched off. */
export function isLetterKey(key: string): boolean {
  const parts = partsOf(key);
  return (
    !parts.some(p => p === "Mod" || p === "Ctrl" || p === "Alt" || p === "Meta") && (parts.at(-1) ?? "").length === 1
  );
}

const SIGNS: Record<string, string> = mac
  ? {
      Mod: "⌘",
      Ctrl: "⌃",
      Alt: "⌥",
      Shift: "⇧",
      ArrowLeft: "←",
      ArrowRight: "→",
      ArrowUp: "↑",
      ArrowDown: "↓",
      Escape: "esc",
      Delete: "⌦",
      Backspace: "⌫",
    }
  : {
      Mod: "Ctrl",
      Meta: "Win",
      ArrowLeft: "←",
      ArrowRight: "→",
      ArrowUp: "↑",
      ArrowDown: "↓",
      Escape: "Esc",
      Delete: "Del",
    };

/** How the key is written in tooltips and lists on this system. */
export function keyLabel(keys: string): string {
  const parts = partsOf(keys.split(" ")[0] ?? "").map(p => SIGNS[p] ?? p);
  return mac ? parts.join("") : parts.join("+");
}

/** Electron's spelling, for the native menu; nothing for single letters, which belong to the spectrum. */
export function accelerator(keys: string): string | undefined {
  const first = keys.split(" ")[0] ?? "";
  if (!first || isLetterKey(first) || (!first.includes("+") && !/^F\d+$/.test(first))) return undefined;
  return partsOf(first)
    .map(p => ({ Mod: "CmdOrCtrl", "+": "Plus" })[p] ?? p)
    .join("+");
}
