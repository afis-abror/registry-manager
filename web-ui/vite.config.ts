/// <reference types="vitest/config" />
import { readFileSync } from "node:fs";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Shown in the sidebar next to the server version.
const webVersion: string = JSON.parse(readFileSync("package.json", "utf8")).version;
const backend = process.env.BACKEND_URL ?? "http://localhost:7790";

export default defineConfig({
  plugins: [react()],
  define: {
    __WEB_VERSION__: JSON.stringify(webVersion),
  },
  build: {
    rolldownOptions: {
      output: {
        // Libraries change less often than the app, so they get their own
        // chunks: a UI release re-downloads only the app code.
        codeSplitting: {
          groups: [
            { name: "react", test: /node_modules[\\/](react|react-dom|scheduler|react-router|react-router-dom)[\\/]/ },
            { name: "radix", test: /node_modules[\\/]@radix-ui[\\/]/ },
            { name: "query", test: /node_modules[\\/]@tanstack[\\/]/ },
            { name: "vendor", test: /node_modules[\\/]/ },
          ],
        },
      },
    },
  },
  server: {
    proxy: {
      "/api": { target: backend, changeOrigin: true },
      "/auth": { target: backend, changeOrigin: true },
      "/health": { target: backend, changeOrigin: true },
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
  },
});
