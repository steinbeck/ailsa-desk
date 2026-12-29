// Bundles main process and preload into out/. Nothing from node_modules is shipped.
import { copyFileSync, readFileSync } from "node:fs";
import { build } from "esbuild";

// Public keys of the releases; the matching private key exists only as a secret of the release workflow. Test builds name others.
const keys =
  process.env.AILSA_DESK_UPDATE_KEYS?.split(",") ?? JSON.parse(readFileSync("update-keys.json", "utf8")).keys;
// An app with a damaged key refuses every update without a word.
for (const key of keys) if (!/^[A-Za-z0-9+/]{43}=$/.test(key)) throw new Error(`not a public key: ${key}`);

const common = {
  define: { UPDATE_KEYS: JSON.stringify(keys) },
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
