import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { host: "localhost", port: 5173, strictPort: true, watch: { ignored: ["**/target/**"] } },
  build: { target: "es2023", assetsInlineLimit: 0 },
  test: { include: ["tests/**/*.test.{ts,tsx}"], environment: "jsdom", setupFiles: ["tests/setup.ts"] },
});
