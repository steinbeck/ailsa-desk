"use strict";

// src/preload.ts
var import_electron = require("electron");
var listen = (channel, listener) => {
  import_electron.ipcRenderer.on(channel, (_event, value) => listener(value));
};
var shell = {
  platform: process.platform,
  send: (frame) => import_electron.ipcRenderer.send("frame", frame),
  onFrame: (listener) => {
    listen("frame", listener);
    import_electron.ipcRenderer.send("listening");
  },
  onClosed: (listener) => listen("closed", () => listener()),
  again: () => import_electron.ipcRenderer.send("again"),
  pickData: (folders) => import_electron.ipcRenderer.invoke("pick-data", folders),
  pickProject: () => import_electron.ipcRenderer.invoke("pick-project"),
  saveAs: (suggested, extensions) => import_electron.ipcRenderer.invoke("save-as", suggested, extensions),
  pathOf: (file) => import_electron.webUtils.getPathForFile(file),
  onOpen: (listener) => {
    listen("open", listener);
    import_electron.ipcRenderer.send("ready-to-open");
  },
  onMenu: (listener) => listen("menu", listener),
  setMenu: (menu) => import_electron.ipcRenderer.send("set-menu", menu),
  openExternal: (url) => import_electron.ipcRenderer.send("open-external", url),
  setAppearance: (mode) => import_electron.ipcRenderer.send("appearance", mode),
  info: () => import_electron.ipcRenderer.invoke("info")
};
import_electron.contextBridge.exposeInMainWorld("ailsaDesk", shell);
