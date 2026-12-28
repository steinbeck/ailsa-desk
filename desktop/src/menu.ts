/** The native menu: the page's list of actions, plus what each system expects of every app. */
import type { MenuItemConstructorOptions } from "electron";
import type { MenuItem, MenuModel } from "../../ui/src/core/transport.ts";
import { type Language, type Word, word } from "./words.ts";

type Entry = MenuItemConstructorOptions;
type Role = NonNullable<Entry["role"]>;
const LINE: Entry = { type: "separator" };

export function template(model: MenuModel, platform: NodeJS.Platform, act: (id: string) => void): Entry[] {
  const { language } = model;
  const mac = platform === "darwin";
  const role = (name: Role, text: Word, accelerator?: string): Entry => ({
    role: name,
    label: word(text, language),
    ...(accelerator ? { accelerator } : {}),
  });
  const own = (item: MenuItem): Entry => ({
    id: item.id,
    label: item.label.replaceAll("&", "&&"),
    enabled: item.enabled,
    ...(item.checked === undefined ? {} : { type: "checkbox" as const, checked: item.checked }),
    ...(item.accelerator ? { accelerator: item.accelerator } : {}),
    click: () => act(item.id),
  });
  const items = (id: string) => model.menus.find(m => m.id === id)?.items ?? [];
  const everything = model.menus.flatMap(m => m.items);
  // On the Mac these two live in the menu with the name of the app.
  const inAppMenu = mac ? ["about", "settings"] : [];
  const settings = everything.find(i => i.id === "settings");
  const about = everything.find(i => i.id === "about");

  const menus = model.menus.map((menu): Entry => {
    const list = items(menu.id)
      .filter(i => !inAppMenu.includes(i.id))
      .map(own);
    if (menu.id === "file") {
      // Only the Mac has such a menu of its own; elsewhere the start screen and the task bar offer the same.
      const after = list.findIndex(e => e.id === "project.open") + 1;
      const recent = { ...role("recentDocuments", "recent"), submenu: [role("clearRecentDocuments", "clearRecent")] };
      if (mac && after > 0) list.splice(after, 0, recent);
      if (mac) list.push(LINE, role("close", "close"));
      else list.push(LINE, role("quit", "exit", platform === "linux" ? "Ctrl+Q" : undefined));
    }
    if (menu.id === "edit") {
      const after = Math.max(-1, ...list.map((e, i) => (e.id === "undo" || e.id === "redo" ? i : -1))) + 1;
      const clipboard = [
        role("cut", "cut"),
        role("copy", "copy"),
        role("paste", "paste"),
        role("selectAll", "selectAll"),
      ];
      list.splice(after, 0, ...(after > 0 ? [LINE] : []), ...clipboard, ...(after < list.length ? [LINE] : []));
    }
    if (menu.id === "view") {
      list.push(LINE, role("zoomIn", "zoomIn"), role("zoomOut", "zoomOut"), role("resetZoom", "resetZoom"));
      list.push(LINE, mac ? fullScreen(word("fullscreen", language)) : role("togglefullscreen", "fullscreen"));
    }
    return {
      id: menu.id,
      label: menu.label.replaceAll("&", "&&"),
      submenu: list,
      ...(menu.id === "help" ? { role: "help" as const } : {}),
    };
  });

  if (!mac) return withLetters(menus);
  const app: Entry = {
    label: "Ailsa-Desk",
    submenu: [
      about ? { ...own(about), label: word("about", language) } : role("about", "about"),
      LINE,
      ...(settings ? [own(settings), LINE] : []),
      role("services", "services"),
      LINE,
      role("hide", "hide"),
      role("hideOthers", "hideOthers"),
      role("unhide", "unhide"),
      LINE,
      role("quit", "quit"),
    ],
  };
  const window: Entry = {
    label: word("window", language),
    role: "windowMenu",
    submenu: [role("minimize", "minimize"), role("zoom", "zoomWindow"), LINE, role("front", "front")],
  };
  const help = menus.findIndex(m => m.id === "help");
  menus.splice(help < 0 ? menus.length : help, 0, window);
  return [app, ...menus];
}

/** Not the role: macOS puts a copy of every entry with its own action beside it, and the menu would name it twice. */
function fullScreen(label: string): Entry {
  return {
    id: "fullscreen",
    label,
    accelerator: "Ctrl+Cmd+F",
    click: (_, window) => window?.setFullScreen(!window.isFullScreen()),
  };
}

/** Windows and Linux: a letter for Alt in every entry, different within a menu as long as there are letters left. */
export function withLetters(entries: Entry[]): Entry[] {
  const taken = new Set<string>();
  return entries.map(entry => {
    const inner = Array.isArray(entry.submenu) ? { submenu: withLetters(entry.submenu) } : {};
    if (!entry.label) return { ...entry, ...inner };
    const label = entry.label;
    const starts = [...label.matchAll(/(?<=^|[\s-])[\p{L}\d]/gu)].map(m => m.index);
    const others = [...label.matchAll(/[\p{L}\d]/gu)].map(m => m.index);
    const at = [...starts, ...others].find(i => !taken.has((label[i] as string).toLowerCase()));
    if (at === undefined) return { ...entry, ...inner };
    taken.add((label[at] as string).toLowerCase());
    return { ...entry, ...inner, label: `${label.slice(0, at)}&${label.slice(at)}` };
  });
}

/** Until the page has sent its own: enough to copy, paste and quit. */
export function firstMenu(language: Language): MenuModel {
  const names = language === "de" ? ["Ablage", "Bearbeiten"] : ["File", "Edit"];
  return {
    language,
    menus: [
      { id: "file", label: names[0] as string, items: [] },
      { id: "edit", label: names[1] as string, items: [] },
    ],
  };
}
