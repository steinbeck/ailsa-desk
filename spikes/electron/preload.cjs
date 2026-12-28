const { contextBridge, ipcRenderer, webUtils } = require("electron");
const listeners = [];
ipcRenderer.on("shell-event", (_e, m) => listeners.forEach((f) => f(m)));
contextBridge.exposeInMainWorld("spikeShell", {
  name: "Electron",
  call: (method, params = {}) => ipcRenderer.invoke("core", method, params),
  open2d: (path) => ipcRenderer.invoke("open2d", path),
  pickFolder: () => ipcRenderer.invoke("pick"),
  info: () => ipcRenderer.invoke("info"),
  ready: (ms) => ipcRenderer.send("ready", ms),
  log: (text) => ipcRenderer.send("note", String(text)),
  onEvent: (cb) => { listeners.push(cb); },
});
// A dropped folder arrives as a DOM File; only the preload may turn it into a path.
addEventListener("DOMContentLoaded", () => {
  const send = (m) => listeners.forEach((f) => f(m));
  addEventListener("dragover", (e) => { e.preventDefault(); e.dataTransfer.dropEffect = "copy"; send({ type: "hover", over: true }); });
  addEventListener("dragleave", (e) => { if (!e.relatedTarget) send({ type: "hover", over: false }); });
  addEventListener("drop", (e) => { e.preventDefault(); send({ type: "hover", over: false }); const f = e.dataTransfer.files[0]; if (f) send({ type: "drop", path: webUtils.getPathForFile(f) }); });
});
