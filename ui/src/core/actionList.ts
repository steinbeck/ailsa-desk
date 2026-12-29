/**
 * Everything that can be done, once: name, keys, when it is possible, how it is done. The search for actions, the native
 * menu, the tooltips and the list of keys in the settings are all made from this list.
 */
import { isLetterKey, type KeyPress, keyLabel, keyOfPress, matches } from "./keys";
import { usePreferences } from "./preferences";

export const GROUPS = ["file", "edit", "view", "spectra", "case", "tools", "help"] as const;
export type ActionGroup = (typeof GROUPS)[number];

/** Where its key works: in the whole window, or only while a spectrum or the cross table has the focus. */
export type Scope = "window" | "spectrum" | "correlation";

export interface Action {
  /** `project.open`; also what the native menu sends back. */
  id: string;
  name: () => string;
  group: ActionGroup;
  /** `Mod+O`, `K`; several separated by a space. The user may have chosen others: see `keysOf`. */
  keys?: string;
  scope?: Scope;
  /** Other words to find it by, in any language and from other programs: `.ph`, `apk`, `peak picking`. */
  also?: readonly string[];
  /**
   * Found only if one of these words is asked for. For what changes the case at once and carries the words of other actions in
   * its name: whoever types "formula" and presses Enter wants to enter one, not to take back the one that is there.
   */
  only?: readonly string[];
  /** Whether it is possible now. Impossible ones are shown in grey, not hidden. */
  can?: () => boolean;
  /** For things that are on or off. */
  on?: () => boolean;
  /** Left out of the native menu, because it only makes sense in the window. */
  inMenu?: false;
  act: () => unknown;
}

const list = new Map<string, Action>();

/** Adds actions; called once when a module is loaded. A second one with the same id replaces the first. */
export function provideActions(actions: readonly Action[]): void {
  for (const action of actions) list.set(action.id, action);
}

const sources: (() => readonly Action[])[] = [];

/** Actions that come and go with the case, such as one for each spectrum. They have no keys. */
export function provideSource(source: () => readonly Action[]): void {
  sources.push(source);
}

export function allActions(): readonly Action[] {
  return [...list.values(), ...sources.flatMap(s => s())].sort(
    (a, b) => GROUPS.indexOf(a.group) - GROUPS.indexOf(b.group),
  );
}

export function actionOf(id: string): Action | undefined {
  return list.get(id) ?? sources.flatMap(s => s()).find(a => a.id === id);
}

/** The keys that count: those of the user, else the usual ones. Empty if there are none. */
export function keysOf(action: Action): string {
  const { keys, letter_keys } = usePreferences.getState();
  const chosen = keys[action.id] ?? action.keys ?? "";
  if (letter_keys) return chosen;
  return chosen
    .split(" ")
    .filter(k => k && !isLetterKey(k))
    .join(" ");
}

/** For tooltips: `⌘K`, `Ctrl+K`, or nothing. */
export function keyHint(id: string): string | undefined {
  const action = list.get(id);
  const keys = action ? keysOf(action) : "";
  return keys ? keyLabel(keys) : undefined;
}

/** What a key means in a place. The caller prevents the default if it acts. */
export function actionForKey(e: KeyPress, scope: Scope): Action | undefined {
  if (keyOfPress(e) === null) return undefined;
  for (const action of list.values()) {
    if ((action.scope ?? "window") === scope && matches(keysOf(action), e)) return action;
  }
  return undefined;
}

let last = { id: "", at: 0 };

/** Carries an action out if it is possible. */
export function act(id: string, from: "window" | "menu" = "window"): boolean {
  const action = actionOf(id);
  // Some systems report a menu key to the page and to the menu.
  if (from === "menu" && last.id === id && performance.now() - last.at < 150) return true;
  if (!action || action.can?.() === false) return false;
  last = { id, at: performance.now() };
  void action.act();
  return true;
}
