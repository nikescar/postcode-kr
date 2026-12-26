import { defineConfig } from "vitest/config";
import vue from "@vitejs/plugin-vue";
import { resolve } from "path";

export default defineConfig({
  plugins: [vue()],
  resolve: {
    alias: {
      "@nikescar/postcode-kr-core": resolve(__dirname, "../postcode-kr-core/src/index.ts"),
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
  },
});
