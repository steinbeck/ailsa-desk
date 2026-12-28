// Version and output folder come from the environment so that CI can build 0.0.1 and 0.0.2 from one checkout.
import { existsSync } from "node:fs";
const exe = process.platform === "win32" ? ".exe" : "";
export default {
  appId: "dev.ailsa.spike.electron",
  extraMetadata: { version: process.env.SPIKE_VERSION ?? "0.0.1" },
  directories: { output: process.env.SPIKE_OUT ?? "dist" },
  files: ["main.mjs", "core.mjs", "own-updater.mjs", "preload.cjs", "update-key.pem", { from: "../ui/dist", to: "ui" }],
  extraResources: [{ from: process.env.SPIKE_CORE ?? `../core/target/release/spike-core${exe}`, to: `spike-core${exe}` }, ...(existsSync("../bundle") ? [{ from: "../bundle", to: "bundle" }] : [])],
  electronLanguages: ["en", "de"],
  electronFuses: {
    runAsNode: false,
    enableNodeOptionsEnvironmentVariable: false,
    enableNodeCliInspectArguments: false,
    enableEmbeddedAsarIntegrityValidation: true,
    onlyLoadAppFromAsar: true,
    grantFileProtocolExtraPrivileges: false,
    resetAdHocDarwinSignature: true,
  },
  publish: [{ provider: "generic", url: "http://127.0.0.1:8099/builtin" }],
  artifactName: "spike-electron-${version}-${os}-${arch}.${ext}",
  mac: { target: ["dmg", "zip"], category: "public.app-category.education", identity: process.env.SPIKE_MAC_IDENTITY ?? "-", hardenedRuntime: false, notarize: false },
  win: { target: ["nsis"] },
  nsis: { oneClick: true, perMachine: false },
  deb: { packageCategory: "science" },
  linux: { target: ["AppImage", "deb", "rpm"], category: "Science", executableName: "spike-electron" },
};
