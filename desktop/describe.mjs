// Writes update.json and its signature: what the app asks for when it looks for a new version.
//   node describe.mjs --packages <folder> --version 0.2.0 --en <file> --de <file> --key <private key, PEM> --out <folder>
import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: Object.fromEntries(
    ["packages", "version", "en", "de", "key", "out", "date"].map(n => [n, { type: "string" }]),
  ),
});
for (const name of ["packages", "version", "en", "de", "key", "out"])
  if (!values[name]) throw new Error(`--${name} is needed`);
if (!/^\d+\.\d+\.\d+$/.test(values.version)) throw new Error("the version has three numbers");

/** The package from which each system renews itself. deb and rpm are left to the package manager. */
const ENDS = { "darwin-arm64": "-mac-arm64.zip", "win32-x64": "-win-x64.exe", "linux-x64": "-linux-x86_64.AppImage" };
const files = {};
for (const [system, end] of Object.entries(ENDS)) {
  const [name, ...more] = readdirSync(values.packages).filter(n => n === `Ailsa-Desk-${values.version}${end}`);
  if (!name || more.length) continue;
  const bytes = readFileSync(join(values.packages, name));
  files[system] = { name, bytes: bytes.length, sha512: createHash("sha512").update(bytes).digest("base64") };
}
if (Object.keys(files).length === 0) throw new Error(`no package of version ${values.version} in ${values.packages}`);

const manifest = {
  format: 1,
  version: values.version,
  date: values.date ?? new Date().toISOString().slice(0, 10),
  notes: { en: readFileSync(values.en, "utf8").trim(), de: readFileSync(values.de, "utf8").trim() },
  files,
};
const text = Buffer.from(`${JSON.stringify(manifest, null, 1)}\n`);
const key = createPrivateKey(readFileSync(values.key));
mkdirSync(values.out, { recursive: true });
writeFileSync(join(values.out, "update.json"), text);
writeFileSync(join(values.out, "update.json.sig"), `${sign(null, text, key).toString("base64")}\n`);
const open = Buffer.from(createPublicKey(key).export({ format: "jwk" }).x, "base64url").toString("base64");
console.log(`${Object.keys(files).join(", ")}; signed with ${open}`);
