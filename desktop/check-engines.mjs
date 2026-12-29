// Whether the engines in a package are the files that engines/SOURCES.json names. That list says from which source each program
// was built, which is worth something only as long as the checksums fit.
//   node check-engines.mjs <installed program or folder with engines/>
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

/** What does not fit below `resources`; an empty list is good. */
export function engineProblems(resources) {
  const folder = join(resources, "engines");
  const list = join(folder, "SOURCES.json");
  if (!existsSync(list)) return [`${list} is missing`];
  const files = JSON.parse(readFileSync(list, "utf8")).engines.flatMap(engine => engine.files);
  const wrong = files.length ? [] : [`${list} names no programs`];
  for (const { path, sha256 } of files) {
    const file = join(folder, path);
    if (!existsSync(file)) wrong.push(`engines/${path} is missing`);
    else if (createHash("sha256").update(readFileSync(file)).digest("hex") !== sha256)
      wrong.push(`engines/${path} is not the file that SOURCES.json names`);
  }
  const named = new Set(files.map(f => f.path));
  for (const name of readdirSync(join(folder, "bin")))
    if (!named.has(`bin/${name}`)) wrong.push(`engines/bin/${name} is not in SOURCES.json`);
  return wrong;
}

/** The folder with the resources, seen from the program of an installed app. */
const around = program =>
  [program, join(dirname(program), "resources"), join(dirname(program), "..", "Resources")].find(folder =>
    existsSync(join(folder, "engines")),
  ) ?? program;

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [given] = process.argv.slice(2);
  if (!given) throw new Error("which program?");
  const wrong = engineProblems(around(resolve(given)));
  console.log(wrong.length ? wrong.join("\n") : "the engines are the files that SOURCES.json names");
  process.exitCode = wrong.length ? 1 : 0;
}
