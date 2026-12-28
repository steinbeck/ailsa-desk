import "@fontsource-variable/inter";
import { Contours } from "./contours.ts";
import { getShell, type Shell } from "./shell.ts";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const plot = document.querySelector("main")!, axes = $<HTMLCanvasElement>("axes"), level = $<HTMLInputElement>("level");
let viewTimer = 0;
const noteView = () => { clearTimeout(viewTimer); viewTimer = window.setTimeout(() => shell.log(`VIEW ${Object.values(c.view).map((v) => v.toFixed(4)).join(" ")}`), 150); };
const status = (t: string) => { $("status").textContent = t; };
let c: Contours;
try { c = new Contours($<HTMLCanvasElement>("gl")); } catch (e) { $("empty").textContent = `The spectrum view cannot start: ${e instanceof Error ? e.message : e}`; status("No WebGL2"); throw e; }
let shell: Shell, dirty = false, cursor: [number, number] | null = null;
const frames: number[] = [];
let lastFrame = 0;

const css = (n: string) => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const ppm = (axis: "x" | "y", i: number) => { const a = c.meta![axis]; return a.offsetPpm - (i * a.widthPpm) / a.n; };
const index = (axis: "x" | "y", p: number) => { const a = c.meta![axis]; return ((a.offsetPpm - p) * a.n) / a.widthPpm; };

function invalidate() { if (!dirty) { dirty = true; requestAnimationFrame(frame); } }
function frame(t: number) {
  dirty = false;
  if (lastFrame && t - lastFrame < 1000) frames.push(t - lastFrame);
  lastFrame = t;
  c.draw(); drawAxes();
}

function nice(span: number, target: number) { const r = span / target, p = 10 ** Math.floor(Math.log10(r)); return [1, 2, 5, 10].map((m) => m * p).find((s) => s >= r)!; }
function drawAxes() {
  const g = axes.getContext("2d")!, dpr = devicePixelRatio, w = c.cssW, h = c.cssH;
  if (axes.width !== Math.round(w * dpr) || axes.height !== Math.round(h * dpr)) { axes.width = Math.round(w * dpr); axes.height = Math.round(h * dpr); }
  g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, w, h);
  if (!c.meta) return;
  g.font = '11px "Inter Variable"'; g.fillStyle = css("--soft"); g.strokeStyle = css("--line"); g.lineWidth = 1;
  const [x0] = c.toIndex(0, 0), [x1] = c.toIndex(w, 0), [, y0] = c.toIndex(0, h), [, y1] = c.toIndex(0, 0);
  const tick = (axis: "x" | "y", a: number, b: number, target: number, put: (v: number, s: string) => void) => {
    const lo = Math.min(ppm(axis, a), ppm(axis, b)), hi = Math.max(ppm(axis, a), ppm(axis, b)), st = nice(hi - lo, target), dec = Math.max(0, -Math.floor(Math.log10(st)));
    for (let v = Math.ceil(lo / st) * st; v <= hi; v += st) put(v, v.toFixed(dec));
  };
  g.textAlign = "center"; g.textBaseline = "bottom";
  tick("x", x0, x1, w / 90, (v, s) => { const [x] = c.toPx(index("x", v), 0); g.beginPath(); g.moveTo(x + 0.5, h); g.lineTo(x + 0.5, h - 5); g.stroke(); g.fillText(s, x, h - 6); });
  g.textAlign = "right"; g.textBaseline = "middle";
  tick("y", y0, y1, h / 60, (v, s) => { const [, y] = c.toPx(0, index("y", v)); if (y > h - 24) return; g.beginPath(); g.moveTo(w, y + 0.5); g.lineTo(w - 5, y + 0.5); g.stroke(); g.fillText(s, w - 8, y); });
  if (cursor) { const [ix, iy] = c.toIndex(...cursor); $("cursor").textContent = `δ ${ppm("x", ix).toFixed(3)} / ${ppm("y", iy).toFixed(2)} ppm`; }
}

function theme() { c.colors = [rgb(css("--pos")), rgb(css("--neg"))]; invalidate(); }
function fit() { const m = c.meta; if (!m) return; c.measure(); c.view = { cx: (m.x.n - 1) / 2, cy: (m.y.n - 1) / 2, sx: m.x.n / c.cssW, sy: m.y.n / c.cssH }; invalidate(); }
function setLevel() {
  const m = c.meta; if (!m) return;
  const lo = Math.log(m.noise * 3), hi = Math.log(Math.max(m.max, -m.min) * 0.9);
  c.base = Math.exp(lo + (hi - lo) * +level.value);
  $("levelText").textContent = `${(c.base / m.noise).toFixed(1)} σ`;
  invalidate();
}
function zoom(k: number, px = c.cssW / 2, py = c.cssH / 2, only?: "x" | "y") {
  if (!c.meta) return;
  const [ix, iy] = c.toIndex(px, py), v = c.view, lim = (s: number, n: number) => Math.min(Math.max(s, 0.002), n / 200);
  if (only !== "y") v.sx = lim(v.sx * k, c.meta.x.n);
  if (only !== "x") v.sy = lim(v.sy * k, c.meta.y.n);
  const [jx, jy] = c.toIndex(px, py);
  v.cx += ix - jx; v.cy += iy - jy; invalidate();
}

async function open(path: string) {
  status("Opening"); const t0 = performance.now();
  try {
    const { meta, data } = await shell.open2d(path);
    const t1 = performance.now(), up = c.load(meta, data);
    $("empty").hidden = true; document.title = `Shell spike: ${meta.x.nucleus} ${meta.y.nucleus}`;
    fit(); setLevel();
    await new Promise((r) => setTimeout(r, 0));
    result.open = { ms: performance.now() - t0, transferMs: t1 - t0, uploadMs: up, coreMs: meta.totalMs, bytes: data.byteLength };
    shell.log(`OPEN ${meta.path}`);
    status(`${meta.x.n} × ${meta.y.n} points, ${(performance.now() - t0).toFixed(0)} ms`);
  } catch (e) { status(`Could not open: ${e instanceof Error ? e.message : e}`); }
}
async function python() { status("Python is starting"); try { const r = await shell.call("python.call", { values: [1, 2, 39.5] }); result.python = r; status(`Python ${r.python}${r.rdkit ? `, RDKit ${r.rdkit}` : ""}: sum ${r.sum}`); } catch (e) { status(`Python failed: ${e instanceof Error ? e.message : e}`); } }
async function lsd() { status("LSD is running"); try { const r = await shell.call("lsd.run"); result.lsd = r; status(r.state === "done" ? `${r.version}: ${r.solutions} solutions` : `LSD: ${r.state}`); } catch (e) { status(`LSD failed: ${e instanceof Error ? e.message : e}`); } }

const pct = (a: number[], p: number) => { const s = [...a].sort((x, y) => x - y); return s.length ? +s[Math.min(s.length - 1, Math.floor(p * s.length))].toFixed(2) : null; };
const stats = (a: number[]) => ({ n: a.length, p50: pct(a, 0.5), p95: pct(a, 0.95), max: pct(a, 1) });

/** Scripted zoom and pan. Frame intervals come from the display loop, render cost from a forced readback. */
async function bench(seconds = 3) {
  if (!c.meta) return null;
  const keep = { ...c.view }, out: any = { ...c.renderer(), method: c.method, dpr: devicePixelRatio, css: [c.cssW, c.cssH], visible: document.visibilityState };
  const step = (i: number) => {
    const p = (i % 240) / 240, k = Math.exp(-3.2 * (0.5 - 0.5 * Math.cos(2 * Math.PI * p))), m = c.meta!;
    c.view = { sx: (m.x.n / c.cssW) * k, sy: (m.y.n / c.cssH) * k, cx: m.x.n * (0.5 + 0.32 * Math.sin(2 * Math.PI * p)), cy: m.y.n * (0.5 + 0.3 * Math.sin(4 * Math.PI * p)) };
    c.draw(); drawAxes();
  };
  const idle: number[] = [], iv: number[] = [];
  const loop = (work: boolean, into: number[], ms: number) => new Promise<void>((done) => {
    const t0 = performance.now(); let last = 0, i = 0; const guard = setTimeout(done, ms + 3000);
    const f = (t: number) => { if (last) into.push(t - last); last = t; if (work) step(i++); if (performance.now() - t0 < ms) requestAnimationFrame(f); else { clearTimeout(guard); done(); } };
    requestAnimationFrame(f);
  });
  await loop(false, idle, 700); c.gpuMs = [];
  await loop(true, iv, seconds * 1000);
  const cost: number[] = [], px = new Uint8Array(4);
  for (let i = 0; i < 240; i += 4) { const t = performance.now(); step(i); c.gl.readPixels(0, 0, 1, 1, c.gl.RGBA, c.gl.UNSIGNED_BYTE, px); cost.push(performance.now() - t); }
  Object.assign(out, { displayLoop: stats(idle), frame: stats(iv), over20ms: iv.filter((x) => x > 20).length, renderAndRead: stats(cost), gpu: stats(c.gpuMs) });
  c.view = keep; invalidate(); result.bench = out;
  status(`${out.frame.p50} ms median, ${out.frame.p95} ms p95. ${out.renderer}`);
  return out;
}

const result: Record<string, any> = {};
const zoomIn = () => zoom(1 / 1.5), zoomOut = () => zoom(1.5);
const actions: Record<string, () => void> = { open: async () => { const p = await shell.pickFolder(); if (p) void open(p); }, fit, zoomIn, zoomOut, python, lsd, bench: () => void bench() };

/** What the end-to-end tests read. A real app would offer its command layer here instead. */
(window as any).spike = {
  open, bench, fit, zoom, result, frames, stats, shellName: () => shell?.name,
  state: () => ({ view: c.view, meta: c.meta, base: c.base, factor: c.factor, dpr: devicePixelRatio, plot: plot.getBoundingClientRect().toJSON(), status: $("status").textContent, version: $("version").textContent, dark: matchMedia("(prefers-color-scheme: dark)").matches, font: document.fonts.check('13px "Inter Variable"'), buttonWidth: $("bench").getBoundingClientRect().width, focus: document.hasFocus(), visible: document.visibilityState }),
  setView: (v: object) => { Object.assign(c.view, v); invalidate(); },
  setBase: (v: number) => { c.base = v; invalidate(); },
  setMethod: (m: "twopass" | "derivative") => { c.method = m; invalidate(); },
  method: () => c.method,
  setNaive: (on: boolean) => { c.naive = on; invalidate(); },
  setLevel: (x: number) => { level.value = String(x); setLevel(); },
  toPx: (i: number, j: number) => { const b = plot.getBoundingClientRect(), [x, y] = c.toPx(i, j); return [x + b.left, y + b.top]; },
};

async function start() {
  shell = await getShell();
  for (const id of ["open", "python", "lsd", "bench"]) $(id).addEventListener("click", () => actions[id]());
  $("reset").addEventListener("click", fit);
  level.addEventListener("input", setLevel);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", (e) => { theme(); shell.log(`DARK ${e.matches}`); });
  new ResizeObserver(() => { if (c.meta) fit(); }).observe(plot);
  plot.addEventListener("wheel", (e) => { e.preventDefault(); const b = plot.getBoundingClientRect(); zoom(Math.exp((e.deltaMode ? e.deltaY * 30 : e.deltaY) * 0.0022), e.clientX - b.left, e.clientY - b.top, e.shiftKey ? "x" : e.altKey ? "y" : undefined); noteView(); }, { passive: false });
  let last: [number, number] | null = null;
  plot.addEventListener("pointerdown", (e) => { last = [e.clientX, e.clientY]; if (e.button === 0) { plot.setPointerCapture(e.pointerId); } });
  plot.addEventListener("pointermove", (e) => {
    const b = plot.getBoundingClientRect(); cursor = [e.clientX - b.left, e.clientY - b.top];
    // Not movementX: WebKitGTK reports nonsense there.
    if (e.buttons & 1 && plot.hasPointerCapture(e.pointerId) && last) { c.view.cx -= (e.clientX - last[0]) * c.view.sx; c.view.cy += (e.clientY - last[1]) * c.view.sy; }
    last = [e.clientX, e.clientY];
    invalidate();
  });
  plot.addEventListener("pointerup", noteView);
  plot.addEventListener("dblclick", fit);
  shell.onEvent((e) => {
    if (e.type === "menu") actions[e.id]?.();
    else if (e.type === "drop") { result.drop = e.path; void open(e.path); }
    else if (e.type === "hover") plot.classList.toggle("drop", e.over);
    else if (e.type === "progress") status(`LSD is running, ${(e.ms / 1000).toFixed(1)} s`);
    else if (e.type === "update") { result.update = e.text; status(e.text); }
  });
  // The graphics process can go away (driver update, sleep, too little memory). Say so and draw again when it is back.
  c.canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); shell.log(`WEBGL LOST ${(e as WebGLContextEvent).statusMessage}`); status("The graphics driver was reset"); });
  c.canvas.addEventListener("webglcontextrestored", () => { shell.log("WEBGL RESTORED"); location.reload(); });
  theme(); await document.fonts.load('13px "Inter Variable"');
  const i = await shell.info();
  $("version").textContent = `${shell.name} ${i.version}`;
  result.startMs = Date.now() - i.startedAt; shell.ready(result.startMs);
  status(`Ready after ${result.startMs} ms`);
  if (i.autoOpen) await open(i.autoOpen);
  if (i.bench) { // measure without any driver, for machines where none can be attached
    await new Promise((r) => setTimeout(r, 1000));
    const r = await bench(5); c.draw();
    const g = c.gl, px = new Uint8Array(4 * g.drawingBufferWidth * g.drawingBufferHeight); g.readPixels(0, 0, g.drawingBufferWidth, g.drawingBufferHeight, g.RGBA, g.UNSIGNED_BYTE, px);
    let ink = 0; for (let k = 3; k < px.length; k += 4) if (px[k] > 128) ink++;
    shell.log(`BENCH ${JSON.stringify({ ...r, ink, open: result.open })}`);
  }
}
start().catch((e) => status(`Start failed: ${e instanceof Error ? e.message : e}`));
