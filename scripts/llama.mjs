// Fetches the program that runs AI models, llama.cpp, for the Windows installer: the official build, and only the
// parts that Nearfold starts. Also builds the program that locks it down. No AI model is fetched or included.
// Nothing is downloaded when the app runs; this is for whoever builds the installer.
// Usage: node scripts/llama.mjs [folder of the app's program]
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, join, resolve } from "node:path";

if (process.platform !== "win32" || process.arch !== "x64") throw new Error("Only the Windows installer comes with AI so far.");

/** The exact version. Older ones have known holes in how they open model files. A file with other contents is refused. */
const BUILD = "b13368";
const ADDRESS = `https://github.com/ggml-org/llama.cpp/releases/download/${BUILD}/llama-${BUILD}-bin-win-cpu-x64.zip`;
const SUM = "6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f";
/** What llama-server.exe loads. The other tools, and the part that uses other computers, are left out. */
const PARTS = /^(llama-server\.exe|llama-server-impl\.dll|llama-common\.dll|llama\.dll|mtmd\.dll|ggml\.dll|ggml-base\.dll|ggml-cpu-\w+\.dll|libomp\.dll|LICENSE.*)$/;
/** Microsoft's C++ runtime, which the official build needs and does not bring. */
const RUNTIME = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

const work = resolve(process.env.CARGO_TARGET_DIR ?? "target", "llama");
mkdirSync(work, { recursive: true });
const archive = join(work, `${BUILD}.zip`);
const isRight = (bytes) => createHash("sha256").update(bytes).digest("hex") === SUM;
if (!existsSync(archive) || !isRight(readFileSync(archive))) {
  console.log(`Downloading ${ADDRESS}`);
  const answer = await fetch(ADDRESS);
  if (!answer.ok) throw new Error(`llama.cpp: ${answer.status}`);
  const bytes = Buffer.from(await answer.arrayBuffer());
  if (!isRight(bytes)) throw new Error("llama.cpp is not the file that was checked. Its contents have changed.");
  writeFileSync(archive, bytes);
}
const unpacked = join(work, BUILD);
rmSync(unpacked, { recursive: true, force: true });
mkdirSync(unpacked);
// Windows has a tar of its own that reads ZIP files.
execFileSync(join(process.env.SystemRoot, "System32/tar.exe"), ["-xf", archive, "-C", unpacked], { stdio: "inherit" });

/** Visual Studio's build tools keep it in a folder with their version in its name. */
function findRuntime() {
  const installer = join(process.env["ProgramFiles(x86)"] ?? "", "Microsoft Visual Studio/Installer/vswhere.exe");
  const where = ["-latest", "-products", "*", "-find", "VC/Redist/MSVC/**/x64/Microsoft.VC*.CRT/vcruntime140.dll"];
  const found = execFileSync(installer, where, { encoding: "utf8" })
    .split(/\r?\n/)
    .filter((path) => path && !path.includes("onecore"));
  const newest = found.at(-1);
  if (!newest) throw new Error("Microsoft's C++ runtime was not found in the build tools.");
  return resolve(newest, "..");
}

const [folder] = process.argv.slice(2);
const to = folder ?? "target/readers";
// The program may read everything in this folder, so nothing else may ever be in it.
const llama = join(to, "llama");
rmSync(llama, { recursive: true, force: true });
mkdirSync(llama, { recursive: true });
for (const name of readdirSync(unpacked).filter((file) => PARTS.test(file))) copyFileSync(join(unpacked, name), join(llama, name));
const runtime = findRuntime();
for (const name of RUNTIME) copyFileSync(join(runtime, name), join(llama, name));

const env = { ...process.env, PATH: `${process.env.PATH ?? process.env.Path}${delimiter}${join(homedir(), ".cargo", "bin")}` };
const cargo = ["build", "--release", "--locked", "-p", "nearfold-model-runner", "--bins"];
const { status } = spawnSync("cargo", cargo, { env, stdio: "inherit" });
if (status !== 0) process.exit(status ?? 1);
const system = /host: (.+)/.exec(execFileSync("rustc", ["-vV"], { env, encoding: "utf8" }))[1].trim();
const host = join(process.env.CARGO_TARGET_DIR ?? "target", "release", "nearfold-model-host.exe");
copyFileSync(host, join(to, folder ? "nearfold-model-host.exe" : `nearfold-model-host-${system}.exe`));
