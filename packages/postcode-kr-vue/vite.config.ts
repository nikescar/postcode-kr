import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { resolve } from "path";

export default defineConfig({
  plugins: [vue()],
  build: {
    lib: {
      entry: resolve(__dirname, "src/index.ts"),
      formats: ["es"],
      fileName: "index",
    },
    emptyOutDir: false,
    rollupOptions: {
      external: ["vue", "@nikescar/postcode-kr-core"],
    },
  },
});
