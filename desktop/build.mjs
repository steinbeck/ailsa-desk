// Bundles main process and preload into out/. Nothing from node_modules is shipped.
import { copyFileSync } from "node:fs";
import { build } from "esbuild";

const common = {
  bundle: true,
  platform: "node",
  target: "node24",
  external: ["electron"],
  legalComments: "eof",
  logLevel: "warning",
};
await build({ ...common, entryPoints: ["src/main.ts"], outfile: "out/main.js", format: "esm" });
await build({ ...common, entryPoints: ["src/preload.ts"], outfile: "out/preload.cjs", format: "cjs" });
copyFileSync("icons/icon-512.png", "out/icon.png");
