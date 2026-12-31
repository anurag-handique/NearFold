// Builds the two programs that read documents and puts them where the app looks for them, or where the
// installer takes them from.
// Usage: node scripts/readers.mjs [folder of the app's program]
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, join } from "node:path";

const [folder] = process.argv.slice(2);
const env = { ...process.env, PATH: `${process.env.PATH ?? process.env.Path}${delimiter}${join(homedir(), ".cargo", "bin")}` };
const cargo = ["build", "--release", "--locked", "-p", "nearfold-extract-worker", "-p", "nearfold-extract-pdf", "--bins"];
const { status } = spawnSync("cargo", cargo, { env, stdio: "inherit" });
if (status !== 0) process.exit(status ?? 1);

const target = process.env.CARGO_TARGET_DIR ?? "target";
const end = process.platform === "win32" ? ".exe" : "";
// Tauri wants the name of the system in the name and takes it out again.
const system = /host: (.+)/.exec(execFileSync("rustc", ["-vV"], { env, encoding: "utf8" }))[1].trim();
const to = folder ?? "target/readers";
mkdirSync(to, { recursive: true });
for (const name of ["nearfold-extract-worker", "nearfold-extract-pdf"]) {
  copyFileSync(join(target, "release", name + end), join(to, folder ? name + end : `${name}-${system}${end}`));
}
