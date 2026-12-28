/** The way to the core. The shell offers `window.ailsaDesk`; in a browser during development a WebSocket stands in. */

export type MenuAction = string;

export interface Shell {
  platform: "darwin" | "win32" | "linux";
  /** Frames as described in `crates/desk-app/src/wire.rs`, without the leading length. */
  send(frame: Uint8Array): void;
  onFrame(listener: (frame: Uint8Array) => void): void;
  onClosed(listener: () => void): void;
  /** Native dialogs; an empty list or null if cancelled. */
  pickData(folders: boolean): Promise<string[]>;
  pickProject(): Promise<string | null>;
  saveAs(suggested: string, extensions: string[]): Promise<string | null>;
  /** Path of something dropped on the window. */
  pathOf(file: File): string;
  onMenu(listener: (action: MenuAction) => void): void;
  /** Lets the native menu know what can be done now and how undo reads. */
  setMenu(state: { undo: string | null; redo: string | null; project: boolean; language: string }): void;
  openExternal(url: string): void;
}

declare global {
  interface Window {
    ailsaDesk?: Shell;
  }
}

/** Development only: `node dev/bridge.mjs` runs the core behind a WebSocket on this computer. */
function browserShell(): Shell {
  const socket = new WebSocket(`ws://127.0.0.1:${new URLSearchParams(location.search).get("bridge") ?? "5198"}`);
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
    setMenu: () => {},
    openExternal: url => window.open(url, "_blank", "noreferrer"),
  };
}

export const shell: Shell = window.ailsaDesk ?? browserShell();
