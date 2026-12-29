/**
 * What a release says about itself: a small file, signed with Ed25519 by the release workflow. The signature covers size and
 * SHA-512 of every package, so it is enough to trust the keys built into the app. Where the files come from does not matter.
 */
import { createPublicKey, verify } from "node:crypto";
import { Said } from "../reason.ts";

export interface PackageFile {
  name: string;
  bytes: number;
  sha512: string;
}

export interface Manifest {
  format: 1;
  version: string;
  date: string;
  notes: { en: string; de: string };
  /** `darwin-arm64`, `win32-x64`, `linux-x64` (the AppImage). */
  files: Record<string, PackageFile>;
}

export class Untrusted extends Said {}

const VERSION = /^(\d{1,5})\.(\d{1,5})\.(\d{1,5})$/;

/** Whether `a` is newer than `b`. An unreadable version is never newer. */
export function newer(a: string, b: string): boolean {
  const [x, y] = [VERSION.exec(a), VERSION.exec(b)];
  if (!x || !y) return false;
  for (let i = 1; i <= 3; i++) {
    const difference = Number(x[i]) - Number(y[i]);
    if (difference !== 0) return difference > 0;
  }
  return false;
}

/** `keys`: public keys, 32 bytes in base64. One is in use, another one waits in case the first is lost. */
export function readManifest(bytes: Uint8Array, signature: string, keys: readonly string[]): Manifest {
  const given = Buffer.from(signature.trim(), "base64");
  const trusted =
    given.length === 64 &&
    keys.some(key => {
      const x = Buffer.from(key, "base64").toString("base64url");
      return verify(null, bytes, createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x }, format: "jwk" }), given);
    });
  if (!trusted) throw new Untrusted("the signature does not match", "die Signatur passt nicht");
  const found = JSON.parse(Buffer.from(bytes).toString("utf8")) as Manifest;
  const fine =
    found.format === 1 &&
    VERSION.test(found.version) &&
    typeof found.date === "string" &&
    typeof found.notes?.en === "string" &&
    typeof found.notes.de === "string" &&
    Object.values(found.files ?? {}).every(
      f =>
        /^[\w.-]{1,120}$/.test(f.name) &&
        Number.isSafeInteger(f.bytes) &&
        f.bytes > 0 &&
        /^[\w+/]{86}==$/.test(f.sha512),
    );
  if (!fine)
    throw new Untrusted(
      "the description of the release cannot be read",
      "die Beschreibung der Veröffentlichung ist nicht lesbar",
    );
  return found;
}
