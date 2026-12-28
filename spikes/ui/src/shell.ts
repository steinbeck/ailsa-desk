/** The only place that knows which shell it runs in. */
export interface Axis { n: number; sf: number; offsetPpm: number; widthPpm: number; nucleus: string | null }
export interface Meta { path: string; x: Axis; y: Axis; levels: [number, number][]; noise: number; min: number; max: number; readMs: number; totalMs: number }
export type ShellEvent = { type: "menu"; id: string } | { type: "drop"; path: string } | { type: "hover"; over: boolean } | { type: "progress"; ms: number } | { type: "update"; text: string };
export interface Shell {
  name: string;
  call(method: string, params?: object): Promise<any>;
  open2d(path: string): Promise<{ meta: Meta; data: ArrayBuffer }>;
  pickFolder(): Promise<string | null>;
  info(): Promise<{ version: string; startedAt: number; autoOpen: string | null; bench: boolean }>;
  ready(ms: number): void;
  log(text: string): void;
  onEvent(cb: (e: ShellEvent) => void): void;
}

async function tauriShell(): Promise<Shell> {
  const [{ invoke }, { listen }, { getCurrentWebview }] = await Promise.all([import("@tauri-apps/api/core"), import("@tauri-apps/api/event"), import("@tauri-apps/api/webview")]);
  return {
    name: "Tauri",
    call: (method, params = {}) => invoke("core_call", { method, params }),
    async open2d(path) {
      // Raw response: u32 length of the JSON metadata, metadata padded to 4 bytes, then the float data.
      const buf = await invoke<ArrayBuffer>("open2d", { path });
      const n = new DataView(buf).getUint32(0, true);
      return { meta: JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, n))), data: buf.slice(4 + n) };
    },
    pickFolder: () => invoke("pick_folder"),
    info: () => invoke("info"),
    ready: (ms) => void invoke("ready", { ms }),
    log: (text) => void invoke("note", { text }),
    onEvent(cb) {
      void listen<ShellEvent>("shell-event", (e) => cb(e.payload));
      void getCurrentWebview().onDragDropEvent((e) => {
        if (e.payload.type === "drop") { cb({ type: "hover", over: false }); if (e.payload.paths[0]) cb({ type: "drop", path: e.payload.paths[0] }); }
        else cb({ type: "hover", over: e.payload.type !== "leave" });
      });
    },
  };
}

declare global { interface Window { spikeShell?: Shell; __TAURI_INTERNALS__?: unknown } }

export async function getShell(): Promise<Shell> {
  if (window.spikeShell) return window.spikeShell;
  if (window.__TAURI_INTERNALS__) return tauriShell();
  throw new Error("no shell");
}
