import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { host: "localhost", port: 5173, strictPort: true },
  // Never inline files as data: addresses; the content security policy refuses them.
  build: { assetsInlineLimit: 0 },
  test: {
    include: ["tests/**/*.test.{ts,tsx}"],
    environment: "happy-dom",
    // The app opens at 1100 by 720.
    environmentOptions: { happyDOM: { width: 1100, height: 720 } },
    // Generous, because the full check runs everything at once.
    testTimeout: 20_000,
    setupFiles: ["tests/setup.ts"],
  },
});
