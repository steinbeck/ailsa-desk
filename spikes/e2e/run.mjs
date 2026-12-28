/**
 * Drive an installed package like a user would, take pictures, and check what can be checked.
 * run.mjs --shell tauri|electron --exe PATH [--release-exe PATH] --app "Spike Tauri" --data DIR --out DIR
 * --release-exe: package without test server, used for the part that works through the desktop only.
 */
import { execFile, spawn } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs, promisify } from "node:util";
import { mac, sleep, start, until, win } from "./drive.mjs";

const { values: o } = parseArgs({ options: Object.fromEntries(["shell", "exe", "release-exe", "app", "data", "out", "python", "lsd", "skip", "desk", "app-python", "args"].map((k) => [k, { type: "string" }])) });
const here = import.meta.dirname, out = (f) => join(o.out, f), py = o.python ?? (win ? "python" : "python3");
mkdirSync(o.out, { recursive: true });
const run = promisify(execFile);
const python = async (script, ...a) => (await run(py, [join(here, script), ...a.map(String)], { timeout: 90000 })).stdout.trim();
const desk = async (...a) => (await python("desk.py", ...a)).split("\n").at(-1); // libraries chat on stdout
const results = { shell: o.shell, platform: `${process.platform}-${process.arch}`, steps: {}, data: {} };
const save = () => writeFileSync(out("results.json"), JSON.stringify(results, null, 1));
async function step(name, f) {
  if (o.skip?.split(",").includes(name)) return;
  const t = Date.now();
  try { const r = await f(); results.steps[name] = { ok: r !== false, ms: Date.now() - t, note: typeof r === "string" ? r : undefined }; }
  catch (e) { results.steps[name] = { ok: false, ms: Date.now() - t, note: String(e.stderr || e.message || e).trim().split("\n").slice(-3).join(" | ") }; await desk("shot", out(`fail-${name}.png`)).catch(() => {}); }
  console.log(results.steps[name].ok ? "ok  " : "FAIL", name, results.steps[name].note ?? ""); save();
}

const env = { ...(o["app-python"] ? { SPIKE_PYTHON: o["app-python"] } : {}), ...(o.lsd ? { SPIKE_LSD: o.lsd } : {}) };
const usnic = join(o.data, "usnic-hmbc"), dense = join(o.data, "dense-hmbc");
const args = o.args ? o.args.split(/[ ,]/) : [];
let a = await start({ shell: o.shell, exe: o.exe, args, env, log: out("app.log") }), d = a.d;
Object.assign(results.data, { via: d.via, trustedInput: d.trusted, version: a.version, readyMs: [a.readyMs] });
const state = () => d.eval(() => window.spike.state());
const status = (re, ms = 20000) => until(`status ${re}`, async () => { const s = (await state()).status; return re.test(s) && s; }, ms);

await step("start-page", async () => { await d.shot(out("01-start.png")); const s = await state(); results.data.page = s; return s.font; });
await step("open-spectrum", async () => { await d.eval((p) => window.spike.open(p), usnic); await status(/2048 × 2048/); await sleep(300); await d.shot(out("02-spectrum.png")); await desk("shot", out("02-screen.png")); results.data.open = await d.eval(() => window.spike.result.open); });
await step("webgl-on-screen", async () => {
  // What a driver photographs is not always what the screen shows. Four canvases that differ in their context options, each half drawn.
  await d.eval(() => { const kinds = [["webgl2", {}], ["webgl2", { alpha: false }], ["webgl2", { preserveDrawingBuffer: true }], ["webgl", {}]];
    window.probes = kinds.map(([k, o], i) => { const c = document.createElement("canvas"); c.width = 120; c.height = 80; Object.assign(c.style, { position: "fixed", left: `${200 + i * 140}px`, top: "200px", zIndex: 9 }); document.body.append(c);
      const g = c.getContext(k, o); g.clearColor(0.9, 0.1, 0.5, 1); g.clear(g.COLOR_BUFFER_BIT); return c; }); });
  await sleep(600); await desk("shot", out("02-screen-probes.png")); await d.eval(() => { window.probes.forEach((c) => c.remove()); });
});
await step("open-dense", async () => { await d.eval((p) => window.spike.open(p), dense); await status(/4096 × 2048/); await sleep(300); await d.shot(out("03-dense.png")); results.data.openDense = await d.eval(() => window.spike.result.open); });

const box = async () => { const p = (await state()).plot; return { x: p.left, y: p.top, w: p.width, h: p.height }; };
await step("wheel-zoom", async () => {
  const b = await box(), before = (await state()).view, at = [Math.round(b.x + b.w * 0.86), Math.round(b.y + b.h * 0.3)] /* pointer events carry whole pixels */;
  await d.eval(() => { window.spike.frames.length = 0; });
  for (let i = 0; i < 14; i++) await d.wheel(...at, -100);
  await sleep(300); const after = (await state()).view;
  results.data.wheelFrames = await d.eval(() => window.spike.stats(window.spike.frames));
  // The data point under the pointer must stay under the pointer.
  const idx = (v) => [v.cx + (at[0] - b.x - b.w / 2) * v.sx, v.cy - (at[1] - b.y - b.h / 2) * v.sy];
  const [p, q] = [idx(before), idx(after)], drift = Math.max(Math.abs(p[0] - q[0]) / after.sx, Math.abs(p[1] - q[1]) / after.sy);
  await d.shot(out("04-zoomed.png"));
  if (!(after.sx < before.sx / 5)) throw new Error(`scale ${before.sx} to ${after.sx}`);
  if (drift > 1) throw new Error(`the point under the pointer moved by ${drift} px`);
  return `${(before.sx / after.sx).toFixed(1)}-fold, drift ${drift.toFixed(2)} px`;
});
await step("drag-pan", async () => {
  const b = await box(), before = (await state()).view, s = [b.x + b.w * 0.5, b.y + b.h * 0.5];
  await d.drag(s, [s[0] + 200, s[1] + 90]); await sleep(200); const after = (await state()).view;
  const dx = (before.cx - after.cx) / before.sx, dy = (after.cy - before.cy) / before.sy; await d.shot(out("05-panned.png"));
  if (Math.abs(dx - 200) > 2 || Math.abs(dy - 90) > 2) throw new Error(`moved by ${dx.toFixed(1)}, ${dy.toFixed(1)} px instead of 200, 90`);
});
await step("contour-slider", async () => {
  const r = await d.eval(() => { const q = document.getElementById("level").getBoundingClientRect(); return [q.left, q.top, q.width, q.height, Number(document.getElementById("level").value)]; });
  const before = (await state()).base; await d.drag([r[0] + 8 + (r[2] - 16) * r[4], r[1] + r[3] / 2], [r[0] + r[2] * 0.12, r[1] + r[3] / 2]); await sleep(200);
  const after = (await state()).base; await d.shot(out("06-lower-contours.png")); if (!(after < before * 0.6)) throw new Error(`base ${before} to ${after}`);
});
await step("button-python", async () => { await d.click("#python"); return status(/^Python \d.*42\.5/); });
await step("button-lsd", async () => { await d.click("#lsd"); const s = await status(/LSD-?.*solutions|LSD failed/); await d.shot(out("07-lsd.png")); if (!/: 6 solutions/.test(s)) throw new Error(s); return s; });
await step("page-dark", async () => { if (!d.dark) throw new Error("this driver cannot switch the colour scheme"); await d.dark(true); await sleep(200); await d.shot(out("08-dark.png")); const s = (await state()).dark; await d.dark(false); return s; });
await step("driver-folder-drop", async () => {
  if (!d.dropFolder) throw new Error("this driver cannot drop files");
  const b = await box(); await d.dropFolder(b.x + 300, b.y + 300, usnic); await sleep(1500); const r = await d.eval(() => window.spike.result.drop ?? null); if (r !== usnic) throw new Error(`page got ${r}`);
});

await step("peak-positions", async () => {
  await python("peaks.py", "plan", usnic, out("peaks.json")); mkdirSync(out("peaks"), { recursive: true });
  await d.eval((p) => window.spike.open(p), usnic); await status(/2048 × 2048/); await sleep(300);
  const shots = [], picks = JSON.parse(readFileSync(out("peaks.json"))).isolated;
  for (const method of ["twopass", "derivative"]) for (const mode of ["whole", "one", "close"]) for (const [n, peak] of picks.entries()) {
    if (mode !== "whole" && n >= 6) break;
    await d.eval(([m, p, w]) => { const s = window.spike; s.setMethod(w); s.fit(); if (m === "one") s.setView({ cx: p.i + 3.3, cy: p.j - 2.7, sx: 1, sy: 1 }); if (m === "close") s.setView({ cx: p.i + 1.37, cy: p.j - 0.71, sx: 0.04, sy: 0.04 }); s.setBase(Math.abs(p.v) * 0.6); }, [mode, peak, method]);
    await sleep(120); const file = `${method}-${mode}-${n}.png`; await d.shot(out(join("peaks", file)));
    shots.push({ file, mode: `${method} ${mode}`, close: mode === "close", peak, radius: mode === "close" ? 70 : 5, state: await state(), innerWidth: await d.eval(() => innerWidth) });
  }
  writeFileSync(out("peaks/shots.json"), JSON.stringify(shots));
  const s = JSON.parse(await python("peaks.py", "check", out("peaks.json"), out("peaks"), out("peaks-result.json"), usnic)); results.data.peaks = s;
  await d.eval(() => window.spike.setMethod("twopass"));
  if (Object.entries(s).some(([k, m]) => k.startsWith("twopass") && m.within1px !== m.peaks)) throw new Error(JSON.stringify(s)); return JSON.stringify(s);
});
await step("overview-complete", async () => {
  const all = JSON.parse(readFileSync(out("peaks.json"))).all, shots = [];
  for (const [name, naive, method] of [["pyramid", false, "twopass"], ["pyramid-derivative", false, "derivative"], ["naive", true, "twopass"]]) {
    await d.eval(([b, n, w]) => { const s = window.spike; s.setMethod(w); s.fit(); const v = s.state().view; s.setView({ sx: v.sx * 4, sy: v.sy * 4 }); /* thumbnail size, the hard case */ s.setNaive(n); s.setBase(b); }, [Math.abs(all.at(-1).v) * 0.95, naive, method]);
    await sleep(200); const file = out(`09-overview-${name}.png`); await d.shot(file); shots.push({ name, file, state: await state(), innerWidth: await d.eval(() => innerWidth) });
  }
  await d.eval(() => { window.spike.setNaive(false); window.spike.setMethod("twopass"); }); writeFileSync(out("overview.json"), JSON.stringify(shots));
  const r = Object.assign({}, ...(await python("peaks.py", "overview", out("peaks.json"), out("overview.json"))).split("\n").map((l) => JSON.parse(l))); results.data.overview = r;
  if (r.pyramid[0] !== r.pyramid[1]) throw new Error(JSON.stringify(r)); return JSON.stringify(r);
});
await step("bench", async () => { results.data.bench = {}; for (const [k, p, m] of [["usnic", usnic, "twopass"], ["dense", dense, "twopass"], ["dense-derivative", dense, "derivative"]]) { await d.eval((q) => window.spike.open(q), p); await sleep(600); await d.eval((w) => window.spike.setMethod(w), m); results.data.bench[k] = await d.eval(() => window.spike.bench(3)); } await d.eval(() => window.spike.setMethod("twopass")); return `${results.data.bench.usnic.renderer}: ${JSON.stringify(results.data.bench.usnic.frame)}`; });
await a.stop();
if (o.desk === "no") process.exit(0);

// From here on nothing but the desktop: real pointer, real keys, real screen, and the untouched release package.
const exe = o["release-exe"] ?? o.exe;
for (let i = 0; i < 4; i++) await step(`restart-${i}`, async () => { const b = await start({ shell: o.shell, exe, args, env, log: out("restart.log"), attach: false }); results.data.readyMs.push(b.readyMs); if (i === 3) { await sleep(1500); results.data.memoryStart = JSON.parse(await desk("memory", o.app.replace("Spike ", "spike-").toLowerCase()).catch(() => "null"));  } await b.stop(); });
a = await start({ shell: o.shell, exe, args, env: { ...env, SPIKE_OPEN: dense }, log: out("desk.log"), attach: false });
await sleep(2500); await desk("front", a.child.pid);
await step("desk-photo", async () => { await desk("shot", out("20-desktop.png")); results.data.screen = JSON.parse(await desk("size")); });
await step("desk-memory", async () => { results.data.memory = { path: JSON.parse(await desk("memory", o.app)), name: JSON.parse(await desk("memory", o.app.replace("Spike ", "spike-").toLowerCase())) }; });
const [W, H] = results.data.screen ?? [1280, 800], mid = [W * 0.5, H * 0.45];
const logged = (re, ms = 8000) => until(`log ${re}`, () => re.test(a.logText()), ms);
const view = () => a.logText().split("\n").filter((l) => l.includes(" VIEW ")).at(-1)?.split(" ").slice(2).map(Number);
await step("desk-click", async () => { await desk("click", ...mid); });
await step("desk-wheel", async () => { await desk("scroll", ...mid, win ? 240 : 3, 8); await sleep(600); await desk("shot", out("21-desk-wheel.png")); const v = view(); if (!v || !(v[2] < 3)) throw new Error(`the view did not zoom: ${v}`); return `points per pixel ${v[2]}`; });
await step("desk-drag", async () => { const u = view(); await desk("drag", ...mid, mid[0] + 180, mid[1] + 60); await sleep(600); await desk("shot", out("22-desk-drag.png")); const w = view(), px = (u[0] - w[0]) / u[2]; if (!(px > 150 && px < 190)) throw new Error(`moved by ${px} px instead of 180`); return `moved by ${px.toFixed(1)} px`; });
await step("desk-shortcut", async () => { await desk("keys", "mod+shift+l"); await logged(/MENU lsd/); await sleep(800); await desk("shot", out("23-desk-shortcut.png")); });
await step("desk-menu", async () => { const n = a.logText().split("MENU lsd").length; await desk("menu", a.child.pid, "Tools", "Run LSD", out("24-desk-menu.png")); await until("second menu call", () => a.logText().split("MENU lsd").length > n, 8000); });
await step("desk-dialog", async () => { await desk("keys", "mod+o"); await logged(/MENU open/); await sleep(2500); await desk("shot", out("25-desk-dialog.png")); await desk("dialog", usnic, out("26-desk-dialog-path.png")); await sleep(2000); await desk("shot", out("27-desk-dialog-done.png")); await logged(/OPEN .*usnic-hmbc/); });
await step("desk-dark", async () => { await desk("dark", "1"); await sleep(1500); await desk("shot", out("28-desk-dark.png")); await logged(/DARK true/, 4000).finally(() => desk("dark", "0")); });
await step("desk-folder-drop", async () => {
  const s = spawn(py, [join(here, "desk.py"), "source", dense, "14"], { stdio: "inherit" }); await sleep(3000); const n = a.logText().split("OPEN ").length;
  try { await desk("shot", out("29-desk-drag-source.png")); await desk("drag", 75, 90, mid[0], mid[1] + 100); await sleep(2500); await desk("shot", out("30-desk-drop.png")); await until("OPEN in the log", () => a.logText().split("OPEN ").length > n, 5000); if (!/OPEN .*dense-hmbc/.test(a.logText().split("\n").filter((l) => l.includes("OPEN ")).at(-1))) throw new Error("wrong folder"); } finally { s.kill(); }
});
await a.stop();
save();
const bad = Object.entries(results.steps).filter(([, s]) => !s.ok);
console.log(`${Object.keys(results.steps).length - bad.length} steps passed, ${bad.length} failed: ${bad.map(([k]) => k).join(", ")}`);
process.exit(process.env.SPIKE_STRICT && bad.length ? 1 : 0);
