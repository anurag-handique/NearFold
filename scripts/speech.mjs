// Fetches what turns speech into text, sherpa-onnx with ONNX Runtime, and the small model that finds speech in a
// recording: the official files, and only the parts that Nearfold loads. Also builds the program that locks them
// down. No model that understands speech is fetched or included.
// Nothing is downloaded when the app runs; this is for whoever builds it.
// Usage: node scripts/speech.mjs [folder of the app's program]
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, join, resolve } from "node:path";
import { copyRuntime } from "./msvc-runtime.mjs";

if (process.arch !== "x64" || !["win32", "linux"].includes(process.platform)) throw new Error("Voice needs 64-bit Windows or Linux.");
const windows = process.platform === "win32";
const end = windows ? ".exe" : "";

/** The exact version, which crates/speech expects. This build has no part that speaks. */
const VERSION = "2.0.4";
const NAME = `sherpa-onnx-v${VERSION}-${windows ? "win-x64-shared-MD-Release" : "linux-x64-shared"}-no-tts`;
const PARTS = windows ? ["onnxruntime.dll", "sherpa-onnx-c-api.dll"] : ["libonnxruntime.so", "libsherpa-onnx-c-api.so"];
const FINDER = "silero_vad_v5.onnx";
/** A file with other contents is refused. */
const FILES = {
  [`${NAME}.tar.bz2`]: [
    `https://github.com/k2-fsa/sherpa-onnx/releases/download/v${VERSION}/${NAME}.tar.bz2`,
    windows ? "1499cb2ef70798fec2cd9061ef7d632b4cd437bb6505d253d19f8fa4156bba24" : "cfcec5d93bf52bd3d4653fe766a6cf6018ca2986563a4245617b9353c1eb1327",
  ],
  [FINDER]: [
    "https://raw.githubusercontent.com/snakers4/silero-vad/v5.0/files/silero_vad.onnx",
    "6b99cbfd39246b6706f98ec13c7c50c6b299181f2474fa05cbc8046acc274396",
  ],
};

const work = resolve(process.env.CARGO_TARGET_DIR ?? "target", "speech");
mkdirSync(work, { recursive: true });
for (const [name, [address, sum]] of Object.entries(FILES)) {
  const path = join(work, name);
  const isRight = (bytes) => createHash("sha256").update(bytes).digest("hex") === sum;
  if (existsSync(path) && isRight(readFileSync(path))) continue;
  console.log(`Downloading ${address}`);
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`${name}: ${answer.status}`);
  const bytes = Buffer.from(await answer.arrayBuffer());
  if (!isRight(bytes)) throw new Error(`${name} is not the file that was checked. Its contents have changed.`);
  writeFileSync(path, bytes);
}
rmSync(join(work, NAME), { recursive: true, force: true });
const tar = windows ? join(process.env.SystemRoot, "System32/tar.exe") : "tar";
execFileSync(tar, ["-xf", join(work, `${NAME}.tar.bz2`), "-C", work, ...PARTS.map((part) => `${NAME}/lib/${part}`)], { stdio: "inherit" });

const [folder] = process.argv.slice(2);
const to = folder ?? "target/readers";
// The program may read everything in this folder, so nothing else may ever be in it.
const speech = join(to, "speech");
rmSync(speech, { recursive: true, force: true });
mkdirSync(speech, { recursive: true });
for (const part of PARTS) copyFileSync(join(work, NAME, "lib", part), join(speech, part));
copyFileSync(join(work, FINDER), join(speech, FINDER));
if (windows) copyRuntime(speech);

const env = { ...process.env, PATH: `${process.env.PATH ?? process.env.Path}${delimiter}${join(homedir(), ".cargo", "bin")}` };
const { status } = spawnSync("cargo", ["build", "--release", "--locked", "-p", "nearfold-speech", "--bins"], { env, stdio: "inherit" });
if (status !== 0) process.exit(status ?? 1);
const system = /host: (.+)/.exec(execFileSync("rustc", ["-vV"], { env, encoding: "utf8" }))[1].trim();
const host = join(process.env.CARGO_TARGET_DIR ?? "target", "release", `nearfold-speech-host${end}`);
copyFileSync(host, join(to, folder ? `nearfold-speech-host${end}` : `nearfold-speech-host-${system}${end}`));
