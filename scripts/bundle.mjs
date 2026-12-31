// Builds the installer for Windows, or the DEB and AppImage packages on Linux, with every licence text inside.
// Usage: npm run bundle
import { spawnSync } from "node:child_process";

const windows = process.platform === "win32";
const bundles = windows ? "nsis" : "deb,appimage";
for (const command of [
  "node scripts/notices.mjs",
  "node scripts/readers.mjs",
  "node scripts/tesseract.mjs",
  // The Linux packages come without AI and voice until they were tried in them.
  ...(windows ? ["node scripts/llama.mjs", "node scripts/speech.mjs"] : []),
  `npx tauri build --config src-tauri/bundle.conf.json${windows ? " --config src-tauri/ai.conf.json" : ""} --bundles ${bundles}`,
]) {
  const { status } = spawnSync(command, { shell: true, stdio: "inherit" });
  if (status !== 0) process.exit(status ?? 1);
}
