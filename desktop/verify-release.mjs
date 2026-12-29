// Looks at everything a release would consist of, before anybody can see it, with the eyes of the app: the same code and the
// same keys that decide about an update. Prints a table for the summary of the run; anything missing, strange or not fitting
// ends it.
//   node verify-release.mjs --folder <folder> --version 0.2.0 [--unpacked <folder>] [--keys <file like update-keys.json>]
// `--unpacked` holds packages laid open, each in a folder of its own; the engines in them have to be the ones their list names.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { engineProblems } from "./check-engines.mjs";
import { readManifest } from "./src/update/manifest.ts";

const { values } = parseArgs({
  options: Object.fromEntries(["folder", "version", "keys", "unpacked"].map(name => [name, { type: "string" }])),
});
const { folder, version } = values;
if (!folder || !version) throw new Error("--folder and --version are needed");

const app = `Ailsa-Desk-${version}`;
const EXPECTED = {
  [`${app}-mac-arm64.dmg`]: "macOS",
  [`${app}-mac-arm64.zip`]: "macOS, for updates",
  [`${app}-win-x64.exe`]: "Windows",
  [`${app}-linux-x86_64.AppImage`]: "Linux",
  [`${app}-linux-amd64.deb`]: "Debian, Ubuntu",
  [`${app}-linux-x86_64.rpm`]: "Fedora, openSUSE",
  [`${app}-core.cdx.json`]: "bill of materials: core",
  [`${app}-page.cdx.json`]: "bill of materials: page",
  [`${app}-programs.cdx.json`]: "bill of materials: engines, chemistry runtime, Electron",
  "update.json": "what the app asks for",
  "update.json.sig": "its signature",
};
const LSD = /^lsd-[\d.]+-corresponding-source\.tar\.gz$/;

const wrong = [];
const there = readdirSync(folder).sort();
for (const name of Object.keys(EXPECTED)) if (!there.includes(name)) wrong.push(`${name} is missing`);
if (there.filter(name => LSD.test(name)).length !== 1)
  wrong.push("the source of LSD is missing, which the GPL asks for");
for (const name of there) {
  if (!(name in EXPECTED) && !LSD.test(name)) wrong.push(`${name} does not belong here`);
  if (statSync(join(folder, name)).size === 0) wrong.push(`${name} is empty`);
}

const lists = {};
for (const name of there.filter(n => n.endsWith(".cdx.json"))) {
  const list = JSON.parse(readFileSync(join(folder, name), "utf8"));
  lists[name] = list.components?.length ?? 0;
  if (list.bomFormat !== "CycloneDX" || !lists[name]) wrong.push(`${name} lists nothing`);
}

if (there.includes("update.json") && there.includes("update.json.sig")) {
  const keys = JSON.parse(readFileSync(values.keys ?? join(import.meta.dirname, "update-keys.json"), "utf8")).keys;
  try {
    const manifest = readManifest(
      readFileSync(join(folder, "update.json")),
      readFileSync(join(folder, "update.json.sig"), "utf8"),
      keys,
    );
    if (manifest.version !== version) wrong.push(`update.json speaks of ${manifest.version}`);
    if (!manifest.notes.en || !manifest.notes.de) wrong.push("update.json has no text in one of the languages");
    for (const system of ["darwin-arm64", "win32-x64", "linux-x64"]) {
      const file = manifest.files[system];
      if (!file) wrong.push(`update.json has nothing for ${system}`);
      else if (!there.includes(file.name)) wrong.push(`update.json names ${file.name}, which is not here`);
      else {
        const bytes = readFileSync(join(folder, file.name));
        const sum = createHash("sha512").update(bytes).digest("base64");
        if (bytes.length !== file.bytes || sum !== file.sha512) wrong.push(`${file.name} is not what update.json says`);
      }
    }
  } catch (e) {
    wrong.push(`the app would not believe update.json: ${e.message}`);
  }
}

const opened = [];
if (values.unpacked)
  for (const name of readdirSync(values.unpacked)) {
    const inside = readdirSync(join(values.unpacked, name), { recursive: true });
    const list = inside.find(path => /[\\/]engines[\\/]SOURCES\.json$/.test(path));
    if (!list) wrong.push(`${name}: no engines with a list of their sources`);
    else wrong.push(...engineProblems(join(values.unpacked, name, list, "..", "..")).map(what => `${name}: ${what}`));
    opened.push(name);
  }

console.log(`### Ailsa-Desk ${version}\n\n| File | For | Size |\n|---|---|---|`);
for (const name of there) {
  const bytes = statSync(join(folder, name)).size;
  const size = bytes > 1e6 ? `${(bytes / 1e6).toFixed(1)} MB` : `${Math.ceil(bytes / 1e3)} kB`;
  const more = name in lists ? `, ${lists[name]} entries` : "";
  console.log(`| ${name} | ${EXPECTED[name] ?? (LSD.test(name) ? "source of LSD" : "?")}${more} | ${size} |`);
}
if (wrong.length) {
  console.log(`\n**Not fit for a release:**\n\n${wrong.map(w => `- ${w}`).join("\n")}`);
  process.exitCode = 1;
} else {
  console.log("\nEverything is there, and an app with the keys of this version accepts the description for updates.");
  if (opened.length) console.log(`The engines are the files their list names (${opened.join(", ")}).`);
}
