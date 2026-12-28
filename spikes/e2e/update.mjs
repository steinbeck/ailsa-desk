/**
 * A real update from 0.0.1 to 0.0.2 against a server on this machine.
 * update.mjs --shell electron|tauri --mode builtin|own|tauri --exe PATH --feed DIR --out DIR [--tamper package|manifest] [--expect refuse]
 */
import { execFile } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { join, normalize } from "node:path";
import { parseArgs, promisify } from "node:util";
import { mac, sleep, until, win } from "./drive.mjs";
import { spawn } from "node:child_process";

const run = promisify(execFile);
const { values: o } = parseArgs({ options: Object.fromEntries(["shell", "mode", "exe", "feed", "out", "tamper", "expect", "app"].map((k) => [k, { type: "string" }])) });
mkdirSync(o.out, { recursive: true });
const log = join(homedir(), "spike-shells.log"), name = `${o.shell}-${o.mode}${o.tamper ? `-${o.tamper}` : ""}`, hits = [];
writeFileSync(log, "");
const server = createServer((q, r) => {
  const f = normalize(join(o.feed, decodeURIComponent(new URL(q.url, "http://x").pathname)));
  hits.push(`${q.method} ${q.url}`);
  if (!f.startsWith(normalize(o.feed)) || !existsSync(f) || statSync(f).isDirectory()) { r.writeHead(404).end(); return; }
  const isManifest = /manifest\.json$|latest.*\.(json|yml)$/.test(f), hit = o.tamper === "manifest" ? isManifest : o.tamper === "package" ? /\.(zip|exe|AppImage|gz)$/.test(f) : false;
  if (hit) { const b = Buffer.from(readFileSync(f)); if (isManifest) { const s = b.toString().replaceAll("0.0.2", "0.0.3"); r.end(s); return; } b[b.length >> 1] ^= 1; r.writeHead(200, { "content-length": b.length }).end(b); return; }
  const size = statSync(f).size, m = /bytes=(\d+)-(\d*)/.exec(q.headers.range ?? "");
  if (m) { const a = +m[1], z = m[2] ? +m[2] : size - 1; r.writeHead(206, { "content-range": `bytes ${a}-${z}/${size}`, "content-length": z - a + 1 }); createReadStream(f, { start: a, end: z }).pipe(r); }
  else { r.writeHead(200, { "content-length": size }); createReadStream(f).pipe(r); }
}).listen(8099, "127.0.0.1");

const child = spawn(o.exe, [], { env: { ...process.env, SPIKE_UPDATE_NOW: "1", SPIKE_UPDATE: o.mode, SPIKE_LOG: log, ...(o.shell === "tauri" ? { SPIKE_UPDATE_URL: "http://127.0.0.1:8099/tauri/latest.json" } : {}) }, stdio: "inherit", detached: !win });
const text = () => readFileSync(log, "utf8");
const t0 = Date.now(), result = { name, ok: false };
try {
  await until("0.0.1 ready", () => /READY .*version 0\.0\.1/.test(text()), 60000);
  await until("an outcome", () => /READY .*version 0\.0\.2|UPDATE Update failed/.test(text()), 120000);
  await sleep(mac ? 7000 : 2500);
  const updated = /READY .*version 0\.0\.2/.test(text());
  result.outcome = updated ? "0.0.2 is running" : text().split("\n").find((l) => l.includes("Update failed"))?.replace(/^\d+ /, "");
  result.ok = o.expect === "refuse" ? !updated : updated;
} catch (e) { result.outcome = String(e.message); result.ok = o.expect === "refuse" && !/version 0\.0\.2/.test(text()); }
if (mac && o.shell === "electron") result.keychain = text().split("\n").filter((l) => l.includes("KEYCHAIN")).map((l) => l.replace(/^\d+ /, ""));
result.ms = Date.now() - t0; result.requests = hits;
if (mac) { const app = o.exe.split(".app/")[0] + ".app"; const v = await run("/usr/bin/defaults", ["read", join(app, "Contents/Info"), "CFBundleShortVersionString"]).catch((e) => ({ stdout: e.message })); result.installed = v.stdout.trim(); result.codesign = await run("/usr/bin/codesign", ["--verify", "--deep", "--strict", app]).then(() => "valid", (e) => e.stderr.trim()); }
await run(process.env.SPIKE_PYTHON ?? (win ? "python" : "python3"), [join(import.meta.dirname, "desk.py"), "shot", join(o.out, `${name}.png`)]).catch(() => {});
writeFileSync(join(o.out, `${name}.log`), text()); writeFileSync(join(o.out, `${name}.json`), JSON.stringify(result, null, 1));
console.log(JSON.stringify(result));
server.close(); server.closeAllConnections();
if (win) for (const n of ["Spike Electron.exe", "spike-tauri.exe", "spike-core.exe"]) await run("taskkill", ["/F", "/IM", n]).catch(() => {});
else for (const n of ["Spike Electron", "spike-electron", "spike-tauri", "spike-core", "Spike Tauri"]) await run("pkill", ["-x", n]).catch(() => {});
await sleep(1000); try { child.kill(); } catch {}
if (existsSync(log)) rmSync(log);
rmSync(join(homedir(), "spike-keychain.bin"), { force: true });
if (mac) await run("security", ["delete-generic-password", "-s", "Spike Electron Safe Storage"]).catch(() => {});
process.exit(0);
