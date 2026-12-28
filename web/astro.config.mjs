import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

export default defineConfig({
  build: { inlineStylesheets: "always" },
  vite: { build: { assetsInlineLimit: Infinity }, plugins: [tailwindcss()] },
});
