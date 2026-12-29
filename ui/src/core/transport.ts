/** The way to the core. The shell offers `window.ailsaDesk`; in a browser during development a WebSocket stands in. */

export interface MenuItem {
  /** Sent back by `onMenu`. */
  id: string;
  label: string;
  enabled: boolean;
  checked?: boolean;
  /** Electron's spelling: `CmdOrCtrl+Shift+O`. */
  accelerator?: string;
}

/** The whole menu in the language of the interface. The shell adds only what the system expects. */
export interface MenuModel {
  language: "en" | "de";
  menus: { id: string; label: string; items: MenuItem[] }[];
}

/** Where the app stands with new versions of itself. */
export type UpdateState =
  | { kind: "idle" }
  | { kind: "looking" }
  | { kind: "current"; version: string }
  /** `install`: the app can renew itself. `visit`: the package has to be fetched from the page of the release. */
  | {
      kind: "offered";
      version: string;
      date: string;
      notes: { en: string; de: string };
      bytes: number;
      how: "install" | "visit";
      page: string;
    }
  | { kind: "loading"; version: string; part: number }
  | { kind: "ready"; version: string }
  | { kind: "installing"; version: string }
  | {
      kind: "failed";
      why: "unreachable" | "untrusted" | "damaged" | "install";
      reason: { en: string; de: string };
      /** What the system said, for the log; in English. */
      detail: string;
    };

/** New versions of the app. Nothing goes over the network before one of these is called. */
export interface Updates {
  onState(listener: (state: UpdateState) => void): void;
  look(): void;
  load(): void;
  /** Stops loading; what is there already is used the next time. */
  stop(): void;
  /** Ends the app, puts the new version in place and starts it. */
  install(): void;
}

export interface OpenDocument {
  /** Without the ending of the file. */
  name: string;
  path: string | null;
  unsaved: boolean;
}

export interface Shell {
  platform: "darwin" | "win32" | "linux";
  /** Frames as described in `crates/desk-app/src/wire.rs`, without the leading length. */
  send(frame: Uint8Array): void;
  onFrame(listener: (frame: Uint8Array) => void): void;
  onClosed(listener: () => void): void;
  /** Native dialogs; an empty list or null if cancelled. Only the Mac can offer files and folders at once: "either". */
  pickData(what: "either" | "folders" | "files"): Promise<string[]>;
  pickProject(): Promise<string | null>;
  saveAs(suggested: string, extensions: string[]): Promise<string | null>;
  /** Path of something dropped on the window. */
  pathOf(file: File): string;
  /** Files and folders handed over from outside: double click, "Open with", dropped on the icon of the app. */
  onOpen?(listener: (paths: string[]) => void): void;
  onMenu(listener: (id: string) => void): void;
  setMenu(menu: MenuModel): void;
  openExternal(url: string): void;
  /** What the title bar names; null while no project is open. */
  setDocument?(document: OpenDocument | null): void;
  /** Lets title bar and native menus follow the appearance chosen in the app. */
  setAppearance?(mode: "system" | "light" | "dark"): void;
  /** Text size of the window, 1 as usual. */
  zoom?(): number;
  /** Starts the core again after it has ended. */
  restart?(): void;
  updates?: Updates;
  /** Makes a PDF of a complete document, asks where to put it, and returns the path, or why it failed; null if cancelled. */
  savePdf?(html: string, suggested: string): Promise<string | { failed: { en: string; de: string } } | null>;
  /** For the diagnostic report: names and versions of system and shell, nothing about the person. */
  info?(): Promise<Record<string, string>>;
}

declare global {
  interface Window {
    ailsaDesk?: Shell;
  }
}

/** Development only: `node dev/bridge.mjs` runs the core behind a WebSocket on this computer. */
function browserShell(): Shell {
  // A number, or an address in the query could lead the page to another computer.
  const port = Number(new URLSearchParams(location.search).get("bridge") ?? "5198");
  const socket = new WebSocket(`ws://127.0.0.1:${port}`);
  socket.binaryType = "arraybuffer";
  const waiting: Uint8Array[] = [];
  socket.addEventListener("open", () => {
    for (const frame of waiting.splice(0)) socket.send(frame as Uint8Array<ArrayBuffer>);
  });
  const agent = navigator.userAgent;
  return {
    platform: agent.includes("Mac") ? "darwin" : agent.includes("Windows") ? "win32" : "linux",
    send: frame => {
      if (socket.readyState === WebSocket.OPEN) socket.send(frame as Uint8Array<ArrayBuffer>);
      else waiting.push(frame);
    },
    onFrame: listener => socket.addEventListener("message", e => listener(new Uint8Array(e.data as ArrayBuffer))),
    onClosed: listener => socket.addEventListener("close", listener),
    pickData: async () => window.prompt("Path of a folder or file")?.split("\n").filter(Boolean) ?? [],
    pickProject: async () => window.prompt("Path of a project"),
    saveAs: async suggested => window.prompt("Save as", suggested),
    pathOf: file => file.name,
    onMenu: listener => {
      Object.assign(window, { menu: listener });
    },
    setMenu: model => {
      Object.assign(window, { menuModel: model });
    },
    restart: () => location.reload(),
    openExternal: url => window.open(url, "_blank", "noreferrer"),
  };
}

export const shell: Shell = window.ailsaDesk ?? browserShell();
