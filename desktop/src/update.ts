/** New versions: looking, loading, installing. Every step waits for the user; the network is not touched without one. */
import { readdir, rm } from "node:fs/promises";
import { basename, join } from "node:path";
import { session } from "electron";
import type { UpdateState } from "../../ui/src/core/transport.ts";
import { reasonOf } from "./reason.ts";
import { install, type Way } from "./update/install.ts";
import { Damaged, load, unexpected } from "./update/load.ts";
import { type Manifest, newer, type PackageFile, readManifest, Untrusted } from "./update/manifest.ts";

/** Set when the shell is built, see build.mjs. */
declare const UPDATE_KEYS: readonly string[];

const PROJECT = "https://github.com/steinbeck/ailsa-desk";
/** GitHub keeps the files of a release on hosts of its own. */
const HOSTS = /^(github\.com|([a-z0-9-]+\.)*githubusercontent\.com)$/;

export class Updates {
  private state: UpdateState = { kind: "idle" };
  private found: { manifest: Manifest; file: PackageFile } | null = null;
  private loading: AbortController | null = null;
  private readonly network = session.fromPartition("updates");
  private readonly version: string;
  private readonly way: Way;
  private readonly folder: string;
  private readonly tell: (state: UpdateState) => void;

  /** `folder` for what is loaded; it is emptied when it is no longer needed. */
  constructor(version: string, way: Way, folder: string, tell: (state: UpdateState) => void) {
    this.version = version;
    this.way = way;
    this.folder = folder;
    this.tell = tell;
    this.network.webRequest.onBeforeRequest((request, answer) => {
      const url = URL.parse(request.url);
      answer({ cancel: url?.protocol !== "https:" || !HOSTS.test(url.hostname) });
    });
    // Only the usual name of the browser would tell more than necessary.
    this.network.setUserAgent("Ailsa-Desk");
  }

  now(): UpdateState {
    return this.state;
  }

  private be(state: UpdateState): void {
    this.state = state;
    this.tell(state);
  }

  private fail(error: unknown, otherwise: "unreachable" | "install"): void {
    const why = error instanceof Untrusted ? "untrusted" : error instanceof Damaged ? "damaged" : otherwise;
    const detail = error instanceof Error ? error.message : String(error);
    this.be({ kind: "failed", why, reason: reasonOf(error), detail });
  }

  async look(): Promise<void> {
    if (["looking", "loading", "ready", "installing"].includes(this.state.kind)) return;
    this.be({ kind: "looking" });
    try {
      const get = async (name: string) => {
        const signal = AbortSignal.timeout(20_000);
        const answer = await this.network.fetch(`${PROJECT}/releases/latest/download/${name}`, {
          signal,
          cache: "no-store",
        });
        if (!answer.ok) throw unexpected(answer.status);
        return new Uint8Array(await answer.arrayBuffer());
      };
      const [bytes, signature] = await Promise.all([get("update.json"), get("update.json.sig")]);
      const manifest = readManifest(bytes, Buffer.from(signature).toString("latin1"), UPDATE_KEYS);
      if (!newer(manifest.version, this.version)) {
        this.be({ kind: "current", version: this.version });
        return;
      }
      const file = manifest.files[`${process.platform}-${process.arch}`];
      const how = this.way.kind === "visit" || !file ? "visit" : "install";
      this.found = file ? { manifest, file } : null;
      this.be({
        kind: "offered",
        version: manifest.version,
        date: manifest.date,
        notes: manifest.notes,
        bytes: file?.bytes ?? 0,
        how,
        page: `${PROJECT}/releases/tag/v${manifest.version}`,
      });
    } catch (e) {
      this.fail(e, "unreachable");
    }
  }

  async load(): Promise<void> {
    if (!this.found || this.way.kind === "visit" || this.loading) return;
    const { manifest, file } = this.found;
    const { version } = manifest;
    const stop = new AbortController();
    this.loading = stop;
    this.be({ kind: "loading", version, part: 0 });
    let told = 0;
    try {
      await load(
        `${PROJECT}/releases/download/v${version}/${file.name}`,
        file,
        this.packed(),
        (url, options) => this.network.fetch(url, { ...options, cache: "no-store" }),
        stop.signal,
        part => {
          if (part - told < 0.005 && part < 1) return;
          told = part;
          this.be({ kind: "loading", version, part });
        },
      );
      this.be({ kind: "ready", version });
    } catch (e) {
      if (stop.signal.aborted) {
        this.loading = null;
        this.be({ kind: "idle" });
        return this.look();
      }
      this.fail(e, "unreachable");
    } finally {
      this.loading = null;
    }
  }

  stop(): void {
    this.loading?.abort();
  }

  /** The core has to be at its end already. Returns how to start the new version, or null if the old one goes on. */
  async exchange(note: string): Promise<(() => void) | null> {
    if (this.state.kind !== "ready" || !this.found) return null;
    const { version } = this.found.manifest;
    this.be({ kind: "installing", version });
    try {
      return await install(this.way, this.packed(), this.version, version, note);
    } catch (e) {
      this.fail(e, "install");
      return null;
    }
  }

  private packed(): string {
    return join(this.folder, basename(this.found?.file.name ?? "package"));
  }

  /** After a successful start nothing loaded is needed any more. */
  async tidy(): Promise<void> {
    for (const name of await readdir(this.folder).catch(() => [])) {
      // On Windows the installer may still be at its last words; then the next start removes it.
      await rm(join(this.folder, name), { force: true }).catch(() => {});
    }
  }
}
