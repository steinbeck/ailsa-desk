/** The only door between page and shell. */
import { contextBridge, ipcRenderer, webFrame, webUtils } from "electron";
import type { MenuModel, Shell } from "../../ui/src/core/transport.ts";

const listen = <T>(channel: string, listener: (value: T) => void) => {
  ipcRenderer.on(channel, (_event, value: T) => listener(value));
};

const shell: Shell = {
  platform: process.platform as Shell["platform"],
  send: frame => ipcRenderer.send("frame", frame),
  onFrame: listener => {
    listen("frame", listener);
    // The core speaks first; until now the shell has kept its words.
    ipcRenderer.send("listening");
  },
  onClosed: listener => listen("closed", () => listener()),
  restart: () => ipcRenderer.send("restart"),
  pickData: what => ipcRenderer.invoke("pick-data", what),
  pickProject: () => ipcRenderer.invoke("pick-project"),
  saveAs: (suggested, extensions) => ipcRenderer.invoke("save-as", suggested, extensions),
  pathOf: file => webUtils.getPathForFile(file),
  onOpen: listener => {
    listen("open", listener);
    ipcRenderer.send("ready-to-open");
  },
  onMenu: listener => listen("menu", listener),
  setMenu: (menu: MenuModel) => ipcRenderer.send("set-menu", menu),
  openExternal: url => ipcRenderer.send("open-external", url),
  setDocument: document => ipcRenderer.send("document", document),
  setAppearance: mode => ipcRenderer.send("appearance", mode),
  zoom: () => webFrame.getZoomFactor(),
  updates: {
    onState: listener => {
      listen("update", listener);
      ipcRenderer.send("update-state");
    },
    look: () => ipcRenderer.send("update-look"),
    load: () => ipcRenderer.send("update-load"),
    stop: () => ipcRenderer.send("update-stop"),
    install: () => ipcRenderer.send("update-install"),
  },
  savePdf: (html, suggested) => ipcRenderer.invoke("save-pdf", html, suggested),
  info: () => ipcRenderer.invoke("info"),
};

contextBridge.exposeInMainWorld("ailsaDesk", shell);
