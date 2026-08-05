import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

export default {
  // Lets Svelte components use TypeScript in <script lang="ts">.
  preprocess: vitePreprocess(),
};
