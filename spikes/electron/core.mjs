/** Client for the Rust core: length-prefixed frames over stdio, see spikes/core/src/main.rs. */
import { spawn } from "node:child_process";

export class Core {
  #next = 1; #waiting = new Map(); #blobs = new Map(); #p;
  #head = Buffer.alloc(5); #have = 0; #body = null; #at = 0;
  constructor(exe, onNotify) {
    this.onNotify = onNotify;
    this.#p = spawn(exe, [], { stdio: ["pipe", "pipe", "inherit"], windowsHide: true });
    this.#p.on("error", (e) => this.#fail(e));
    this.#p.on("exit", (c) => this.#fail(new Error(`core ended with ${c}`)));
    this.#p.stdout.on("data", (c) => this.#feed(c));
  }
  #fail(e) { for (const w of this.#waiting.values()) w.reject(e); this.#waiting.clear(); }
  #feed(c) {
    for (let i = 0; i < c.length; ) {
      if (!this.#body) {
        const n = Math.min(5 - this.#have, c.length - i);
        c.copy(this.#head, this.#have, i, i + n); this.#have += n; i += n;
        if (this.#have < 5) return;
        this.#body = Buffer.allocUnsafeSlow(this.#head.readUInt32LE(0)); this.#at = 0;
      }
      const n = Math.min(this.#body.length - this.#at, c.length - i);
      c.copy(this.#body, this.#at, i, i + n); this.#at += n; i += n;
      if (this.#at === this.#body.length) { const b = this.#body, k = this.#head[4]; this.#body = null; this.#have = 0; this.#frame(k, b); }
    }
  }
  #frame(kind, b) {
    if (kind === 1) { this.#blobs.set(b.readUInt32LE(0), b.subarray(4)); return; }
    const m = JSON.parse(b.toString("utf8"));
    if (m.id === undefined) return this.onNotify(m.method, m.params);
    const w = this.#waiting.get(m.id), blob = this.#blobs.get(m.id);
    this.#waiting.delete(m.id); this.#blobs.delete(m.id);
    if (m.error) w?.reject(new Error(m.error.message)); else w?.resolve({ result: m.result, blob });
  }
  call(method, params) {
    const id = this.#next++, b = Buffer.from(JSON.stringify({ jsonrpc: "2.0", id, method, params }));
    const head = Buffer.alloc(5); head.writeUInt32LE(b.length, 0);
    return new Promise((resolve, reject) => { this.#waiting.set(id, { resolve, reject }); this.#p.stdin.write(Buffer.concat([head, b])); });
  }
  end() { this.#p.stdin.end(); }
}
