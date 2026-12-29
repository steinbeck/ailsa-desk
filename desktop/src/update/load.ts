/** Loads a package into a file and checks it while it arrives. What was loaded before an interruption is used again. */
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { mkdir, open, rename, stat, truncate } from "node:fs/promises";
import { dirname } from "node:path";
import { Said } from "../reason.ts";
import type { PackageFile } from "./manifest.ts";

export type Fetch = (
  url: string,
  options: { headers: Record<string, string>; signal: AbortSignal },
) => Promise<Response>;

export class Damaged extends Said {}

/** Not what was asked for, but the page of a fault, with its number. */
export const unexpected = (status: number): Said =>
  new Said(`the server answered with error ${status}`, `der Server antwortet mit Fehler ${status}`);

export async function load(
  url: string,
  wanted: PackageFile,
  target: string,
  fetch: Fetch,
  signal: AbortSignal,
  progress: (part: number) => void,
): Promise<void> {
  await mkdir(dirname(target), { recursive: true });
  if (await matches(target, wanted)) return;
  const partial = `${target}.part`;
  let have = (await stat(partial).catch(() => null))?.size ?? 0;
  if (have >= wanted.bytes) have = 0;
  const headers: Record<string, string> = have > 0 ? { Range: `bytes=${have}-` } : {};
  const answer = await fetch(url, { headers, signal });
  if (!answer.ok || !answer.body) throw unexpected(answer.status);
  // A server that ignores the request for the rest sends everything again.
  if (answer.status !== 206) have = 0;

  const hash = createHash("sha512");
  if (have > 0) for await (const chunk of createReadStream(partial)) hash.update(chunk as Buffer);
  else await truncate(partial).catch(() => {});
  const file = await open(partial, "a");
  let count = have;
  try {
    for await (const chunk of answer.body as unknown as AsyncIterable<Uint8Array>) {
      count += chunk.length;
      if (count > wanted.bytes) break;
      hash.update(chunk);
      await file.write(chunk);
      progress(count / wanted.bytes);
    }
    await file.sync();
  } finally {
    await file.close();
  }
  if (count < wanted.bytes) throw new Said("the connection ended early", "die Verbindung endete zu früh");
  if (count !== wanted.bytes || hash.digest("base64") !== wanted.sha512) {
    // Nothing of it can be used, so the next attempt starts from the beginning.
    await truncate(partial);
    throw new Damaged("the package is not the one that was announced", "das Paket ist nicht das, das angekündigt war");
  }
  await rename(partial, target);
}

export async function matches(path: string, wanted: PackageFile): Promise<boolean> {
  if ((await stat(path).catch(() => null))?.size !== wanted.bytes) return false;
  const hash = createHash("sha512");
  for await (const chunk of createReadStream(path)) hash.update(chunk as Buffer);
  return hash.digest("base64") === wanted.sha512;
}
