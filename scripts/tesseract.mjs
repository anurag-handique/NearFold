// Builds Tesseract, which reads scanned pages, from its public source, and puts it with its language data where
// the app looks for them. Nothing is downloaded when the app runs; this is for whoever builds it.
// The picture libraries, the network library and the archive library that Tesseract can use are left out: it
// is only ever given a plain grey picture. So it consists of Tesseract and Leptonica alone.
// Needs CMake and a C++ compiler. Usage: node scripts/tesseract.mjs [folder of the app's program]
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { availableParallelism } from "node:os";
import { join, resolve } from "node:path";

/** Exact versions. A file with other contents is refused. */
const TESSERACT = "5.5.6";
const LEPTONICA = "1.87.0";
const DATA = "88169441a5a6de8aa40939d709b3db1ab4270774";
const data = (language) => `https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/${DATA}/${language}.traineddata`;
const FILES = {
  "tesseract.tar.gz": [
    `https://github.com/tesseract-ocr/tesseract/archive/refs/tags/${TESSERACT}.tar.gz`,
    "0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd",
  ],
  "leptonica.tar.gz": [
    `https://github.com/DanBloomberg/leptonica/archive/refs/tags/${LEPTONICA}.tar.gz`,
    "fa2b40c5caea96d1bb93a97486262aed8731b69ce25a84a6bf5d25323e33f631",
  ],
  "eng.traineddata": [data("eng"), "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2"],
  "hin.traineddata": [data("hin"), "4c73ffc59d497c186b19d1e90f5d721d678ea6b2e277b719bee4e2af12271825"],
  "osd.traineddata": [data("osd"), "9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff"],
};

const windows = process.platform === "win32";
const end = windows ? ".exe" : "";
const work = resolve(process.env.CARGO_TARGET_DIR ?? "target", "tesseract");
const built = join(work, `tesseract-${TESSERACT}-leptonica-${LEPTONICA}${end}`);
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

const off = (...names) => names.map((name) => `-D${name}=OFF`);
const on = (...names) => names.map((name) => `-D${name}=ON`);

function run(program, args) {
  const { status, error } = spawnSync(program, args, { cwd: work, stdio: "inherit" });
  if (error) throw error;
  if (status !== 0) process.exit(status ?? 1);
}

/** Visual Studio's build tools bring a CMake that is not on the path. */
function findCmake() {
  if (spawnSync("cmake", ["--version"]).status === 0) return "cmake";
  const installer = join(process.env["ProgramFiles(x86)"] ?? "", "Microsoft Visual Studio/Installer/vswhere.exe");
  if (windows && existsSync(installer)) {
    const where = ["-latest", "-products", "*", "-find", "Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe"];
    const [found] = execFileSync(installer, where, { encoding: "utf8" }).split(/\r?\n/);
    if (found) return found;
  }
  throw new Error("CMake was not found.");
}

if (!existsSync(built)) {
  const cmake = findCmake();
  // Windows has a tar of its own. Another one on the path may not accept a drive letter.
  const tar = windows ? join(process.env.SystemRoot, "System32/tar.exe") : "tar";
  const installed = join(work, "installed");
  const build = (part, options) => {
    const [source, folder] = [join(work, part), join(work, `${part}-build`)];
    for (const old of [source, folder]) rmSync(old, { recursive: true, force: true });
    mkdirSync(source);
    run(tar, ["-xzf", `${part}.tar.gz`, "--strip-components=1", "-C", part]);
    run(cmake, [
      "-S",
      source,
      "-B",
      folder,
      "-DCMAKE_BUILD_TYPE=Release",
      `-DCMAKE_INSTALL_PREFIX=${installed}`,
      `-DCMAKE_PREFIX_PATH=${installed}`,
      // The C++ runtime goes inside, so that no other installation is needed.
      ...(windows ? ["-DCMAKE_POLICY_DEFAULT_CMP0091=NEW", "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded"] : []),
      ...(windows ? [] : ["-DCMAKE_EXE_LINKER_FLAGS=-static-libgcc -static-libstdc++"]),
      ...off("BUILD_SHARED_LIBS", "SW_BUILD"),
      ...options,
    ]);
    run(cmake, ["--build", folder, "--config", "Release", "--target", "install", "--parallel", String(availableParallelism())]);
  };
  rmSync(installed, { recursive: true, force: true });
  build("leptonica", off(...["ZLIB", "PNG", "GIF", "JPEG", "TIFF", "WEBP", "OPENJPEG"].map((library) => `ENABLE_${library}`)));
  build("tesseract", [
    ...off("BUILD_TRAINING_TOOLS", "OPENMP_BUILD", "ENABLE_NATIVE", "INSTALL_CONFIGS", "ENABLE_CCACHE"),
    ...on("GRAPHICS_DISABLED", "DISABLE_TIFF", "DISABLE_ARCHIVE", "DISABLE_CURL"),
    ...(windows ? ["-DWIN32_MT_BUILD=ON"] : []),
  ]);
  copyFileSync(join(installed, "bin", `tesseract${end}`), built);
}

const [folder] = process.argv.slice(2);
// Tauri wants the name of the system in the name and takes it out again.
const system = () => /host: (.+)/.exec(execFileSync("rustc", ["-vV"], { encoding: "utf8" }))[1].trim();
const to = folder ?? "target/readers";
mkdirSync(join(to, "tessdata"), { recursive: true });
copyFileSync(built, join(to, folder ? `nearfold-tesseract${end}` : `nearfold-tesseract-${system()}${end}`));
for (const name of Object.keys(FILES).filter((file) => file.endsWith(".traineddata"))) {
  copyFileSync(join(work, name), join(to, "tessdata", name));
}
