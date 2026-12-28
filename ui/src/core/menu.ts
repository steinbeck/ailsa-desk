/** The native menu, made from the list of actions. The shell adds what the system expects: app menu, clipboard, window. */
import { useEffect } from "react";
import { tr, useLanguage } from "../i18n";
import { act, actionForKey, allActions, GROUPS, keysOf } from "./actionList";
import { accelerator } from "./keys";
import { usePreferences } from "./preferences";
import { useProject } from "./project";
import { useSelection } from "./selection";
import { useStage } from "./stage";
import { type MenuModel, shell } from "./transport";

export function menuModel(): MenuModel {
  return {
    language: useLanguage.getState().language,
    menus: GROUPS.map(group => ({
      id: group,
      label: tr(`menu.${group}`),
      items: allActions()
        .filter(a => a.group === group && a.inMenu !== false)
        .map(a => {
          const keys = accelerator(keysOf(a));
          return {
            id: a.id,
            label: a.name(),
            enabled: a.can?.() ?? true,
            ...(a.on ? { checked: a.on() } : {}),
            ...(keys ? { accelerator: keys } : {}),
          };
        }),
    })).filter(m => m.items.length > 0),
  };
}

const isWriting = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));

/** Used once, at the top: keeps the menu up to date and listens for keys that work in the whole window. */
export function useMenuAndKeys(): void {
  useEffect(() => {
    let sent = "";
    let waiting = 0;
    const refresh = () => {
      waiting = 0;
      const model = menuModel();
      const text = JSON.stringify(model);
      if (text === sent) return;
      sent = text;
      shell.setMenu(model);
    };
    // Many small changes in a row lead to one new menu.
    const later = () => {
      waiting ||= window.setTimeout(refresh, 60);
    };
    const stop = [useProject, useSelection, usePreferences, useLanguage, useStage].map(store => store.subscribe(later));
    refresh();
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return;
      const action = actionForKey(e, "window");
      if (!action) return;
      const plain = !(e.metaKey || e.ctrlKey || e.altKey) && e.key.length === 1;
      // In a text field undo belongs to the text.
      if (isWriting(e.target) && (plain || action.id === "undo" || action.id === "redo")) return;
      if (act(action.id)) e.preventDefault();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.clearTimeout(waiting);
      for (const end of stop) end();
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);
}

shell.onMenu(id => void act(id, "menu"));
