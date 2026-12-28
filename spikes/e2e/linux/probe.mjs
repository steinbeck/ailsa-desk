/** Which switches give Chromium a working WebGL2 on a machine without a GPU? probe.mjs EXE DATA OUT.png SWITCHES... */
import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";
const [exe, data, png, ...args] = process.argv.slice(2);
const c = spawn(exe, ["--remote-debugging-port=9333", ...args], { stdio: ["ignore", "ignore", "pipe"] });
let errors = 0; c.stderr.on("data", (d) => { errors += (String(d).match(/ERROR/g) ?? []).length; });
await sleep(4000);
const b = await chromium.connectOverCDP("http://127.0.0.1:9333"), p = b.contexts()[0].pages()[0];
let r;
if (await p.evaluate(() => !window.spike)) r = { status: await p.textContent("#status"), note: await p.textContent("#empty") };
else {
  await p.evaluate((d) => { window.lost = null; document.getElementById("gl").addEventListener("webglcontextlost", () => { window.lost ??= window.stage; }); window.stage = "open"; return window.spike.open(d); }, data); await sleep(1500);
  await p.evaluate(() => { window.stage = "bench"; });
  r = await p.evaluate(() => window.spike.bench(3)); await sleep(300); await p.screenshot({ path: png });
  const lost = await p.evaluate(() => window.lost).catch(() => "reloaded");
  r = { lost, renderer: r?.renderer, loop: r?.displayLoop.p50, frame: r?.frame, render: r?.renderAndRead };
}
console.log(args.join(" ") || "(none)", JSON.stringify(r), "errors", errors);
await b.close(); c.kill(); await sleep(500); process.exit(0);
