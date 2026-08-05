import path from "node:path";

import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

// The Rust core is built separately by `wasm-pack --target web` into `pkg/`,
// which emits a standard ES module plus a `.wasm` that the browser fetches at
// runtime. Vite treats those as ordinary static assets, so no wasm plugin is
// needed.
export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  resolve: {
    alias: {
      $lib: path.resolve("./src/lib"),
    },
  },
  build: {
    // Top-level await in the generated wasm glue requires a modern target.
    target: "esnext",
  },
});
