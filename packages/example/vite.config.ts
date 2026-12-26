import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import vue from "@vitejs/plugin-vue";
import { resolve } from "path";

export default defineConfig({
  plugins: [
    react({ include: /\.(tsx|ts)$/ }),
    vue(),
  ],
  resolve: {
    alias: {
      "@nikescar/postcode-kr-core":  resolve(__dirname, "../core/src/index.ts"),
      "@nikescar/postcode-kr-react": resolve(__dirname, "../react/src/index.ts"),
      "@nikescar/postcode-kr-vue":   resolve(__dirname, "../vue/src/index.ts"),
    },
  },
});
