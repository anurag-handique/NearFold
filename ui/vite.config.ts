import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { host: "localhost", port: 5173, strictPort: true },
  // Never inline files as data: addresses; the content security policy refuses them.
  build: { assetsInlineLimit: 0 },
  test: { include: ["tests/**/*.test.{ts,tsx}"] },
});
