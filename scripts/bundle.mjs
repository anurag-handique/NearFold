// Builds the installer for Windows, or the DEB and AppImage packages on Linux, with every licence text inside, and a
// list of their checksums.
// Usage: npm run bundle
// To sign on Windows, set NEARFOLD_SIGN_COMMAND to the command of the certificate's maker, with %1 for the file.
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

const windows = process.platform === "win32";
const run = (command) => {
  const { status } = spawnSync(command, { shell: true, stdio: "inherit" });
  if (status !== 0) process.exit(status ?? 1);
};
const folders = windows ? ["nsis"] : ["deb", "appimage"];
const made = (folder) => join("target/release/bundle", folder);
// Packages of an earlier version would be taken for new ones.
for (const folder of folders) rmSync(made(folder), { recursive: true, force: true });

const sign = windows ? process.env.NEARFOLD_SIGN_COMMAND : undefined;
const configs = ["src-tauri/bundle.conf.json", ...(windows ? ["src-tauri/ai.conf.json"] : [])];
if (sign) {
  if (!sign.includes("%1")) throw new Error("NEARFOLD_SIGN_COMMAND needs %1 in the place of the file.");
  mkdirSync("target/signing", { recursive: true });
  writeFileSync("target/signing/sign.conf.json", JSON.stringify({ bundle: { windows: { signCommand: sign } } }));
  configs.push("target/signing/sign.conf.json");
}

run("node scripts/notices.mjs");
run("node scripts/readers.mjs");
run("node scripts/tesseract.mjs");
// The Linux packages come without AI and voice until they were tried in them.
if (windows) {
  run("node scripts/llama.mjs");
  run("node scripts/speech.mjs");
}
run(`npx tauri build ${configs.map((file) => `--config ${file}`).join(" ")} --bundles ${folders.join(",")}`);
if (!windows) run("node scripts/appimage.mjs");

const packages = folders.flatMap((folder) =>
  readdirSync(made(folder))
    .filter((name) => /\.(exe|deb|AppImage)$/.test(name))
    .map((name) => join(made(folder), name)),
);
if (packages.length !== folders.length) throw new Error(`${folders.length} packages were expected, not ${packages.length}.`);
if (sign) {
  for (const file of packages) {
    const ask = `(Get-AuthenticodeSignature -LiteralPath '${file}').Status`;
    const status = execFileSync("powershell", ["-NoProfile", "-Command", ask], { encoding: "utf8" }).trim();
    if (status !== "Valid") throw new Error(`${file} is not signed as it should be: ${status}`);
  }
}
const sums = packages.map((file) => `${createHash("sha256").update(readFileSync(file)).digest("hex")}  ${basename(file)}`);
writeFileSync(`target/release/bundle/SHA256SUMS-${process.platform}.txt`, `${sums.join("\n")}\n`);
console.log(`${sign ? "Signed" : "Not signed"}:\n${sums.join("\n")}`);
