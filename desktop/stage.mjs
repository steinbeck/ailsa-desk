// Collects what travels beside the page: core, engines, chemistry runtime.
//   node stage.mjs --core <ailsa-desk-core> --engines <engines-….tar.gz> --chem <ailsa-desk-chem-….tar.gz>
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, renameSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: { core: { type: "string" }, engines: { type: "string" }, chem: { type: "string" }, out: { type: "string" } },
});
if (!values.core || !values.engines || !values.chem) throw new Error("--core, --engines and --chem are needed");
const out = resolve(values.out ?? "stage");
if (existsSync(out)) throw new Error(`${out} exists already; move it away first`);

mkdirSync(join(out, "bin"), { recursive: true });
const core = join(out, "bin", basename(values.core));
copyFileSync(values.core, core);
chmodSync(core, 0o755);

// tar comes with all three systems. It gets relative names, because "C:" would mean another computer to it.
const unpack = (archive, folder) => {
  mkdirSync(folder, { recursive: true });
  copyFileSync(archive, join(folder, "archive.tar.gz"));
  execFileSync("tar", ["-xzf", "archive.tar.gz"], { cwd: folder, stdio: "inherit" });
};
const work = join(out, "..", ".unpacked");
if (existsSync(work)) throw new Error(`${work} exists already; move it away first`);
unpack(values.engines, join(work, "engines"));
mkdirSync(join(out, "engines"));
for (const part of ["bin", "licenses", "SOURCES.json"])
  renameSync(join(work, "engines", part), join(out, "engines", part));
unpack(values.chem, join(work, "chem"));
const [inner] = readdirSync(join(work, "chem")).filter(name => name.startsWith("ailsa-desk-chem-"));
renameSync(join(work, "chem", inner), join(out, "chem"));
for (const needed of ["engines/bin", "chem/runtime.json", "bin"]) {
  if (!existsSync(join(out, needed))) throw new Error(`${needed} is missing`);
}
console.log(`staged in ${out}`);
