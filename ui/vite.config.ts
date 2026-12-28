import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The help articles lie in `docs/help`, outside this folder.
// The page is loaded from the app's own files, so all paths are relative and nothing comes from the network.
export default defineConfig({
  base: "./",
  plugins: [react()],
  build: { outDir: "dist", emptyOutDir: true, sourcemap: false, target: "chrome140" },
  server: { port: 5199, strictPort: true, host: "127.0.0.1", fs: { allow: [".."] } },
});
