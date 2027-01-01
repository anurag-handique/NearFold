// Writes the licence texts of everything inside the app for one system, for the installer and the packages.
// Usage: node scripts/notices.mjs [output file] [Rust target]
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const windows = process.platform === "win32";
const [
  output = "target/notices/THIRD-PARTY-NOTICES.txt",
  target = windows ? "x86_64-pc-windows-msvc" : "x86_64-unknown-linux-gnu",
] = process.argv.slice(2);

const texts = fileURLToPath(new URL("licences/", import.meta.url));
const kept = (name) => readFileSync(join(texts, name), "utf8");
const font = (name) => readFileSync(fileURLToPath(new URL(`../crates/reports/fonts/${name}`, import.meta.url)), "utf8");
const LICENCE_FILE = /^((\w+_)?licen[sc]e|copying|copyright|notice|unlicense)/i;

/** Packages that come without a licence file: a package with the same licence and authors, or a kept text. */
const ELSEWHERE = {
  "alloc-stdlib": { like: "alloc-no-stdlib" },
  dlopen2: { text: "dlopen2.txt" },
  dlopen2_derive: { text: "dlopen2.txt" },
  "libappindicator-sys": { like: "libappindicator" },
  selectors: { like: "cssparser" },
  "sqlite-vec": { text: "sqlite-vec.txt" },
  taffy: { text: "taffy.txt" },
  dasp_sample: { text: "dasp.txt" },
  "webview2-com": { text: "webview2-rs.txt" },
  "webview2-com-macros": { text: "webview2-rs.txt" },
  "webview2-com-sys": { text: "webview2-rs.txt" },
};

function licenceFiles(folder) {
  // Fonts and tables inside a package can have a licence of their own, next to them.
  return readdirSync(folder, { withFileTypes: true, recursive: true })
    .filter((entry) => entry.isFile() && LICENCE_FILE.test(entry.name) && !/\.(rs|js|mjs|ts|c|h|py|json|html)$/i.test(entry.name))
    .map((entry) => readFileSync(join(entry.parentPath, entry.name), "utf8"));
}

function rustPackages() {
  const path = `${process.env.PATH ?? process.env.Path}${delimiter}${join(homedir(), ".cargo", "bin")}`;
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--locked", "--format-version", "1", "--filter-platform", target], {
      encoding: "utf8",
      maxBuffer: 1 << 28,
      env: { ...process.env, PATH: path },
    }),
  );
  const packages = new Map(metadata.packages.map((one) => [one.id, one]));
  const nodes = new Map(metadata.resolve.nodes.map((one) => [one.id, one]));
  const app = metadata.packages.find((one) => one.name === "nearfold");
  const inside = new Set();
  const open = [app.id];
  while (open.length > 0) {
    const id = open.pop();
    if (inside.has(id)) continue;
    inside.add(id);
    // Build and test tools are not in the app.
    for (const { pkg, dep_kinds: kinds } of nodes.get(id).deps) if (kinds.some(({ kind }) => kind === null)) open.push(pkg);
  }
  const byName = (name) => metadata.packages.find((one) => one.name === name);
  return [...inside]
    .map((id) => packages.get(id))
    .filter((one) => one.source !== null)
    .map((one) => {
      let found = licenceFiles(dirname(one.manifest_path));
      const other = ELSEWHERE[one.name];
      if (found.length === 0 && other) found = other.text ? [kept(other.text)] : licenceFiles(dirname(byName(other.like).manifest_path));
      return { name: one.name, version: one.version, licence: one.license, source: `https://crates.io/crates/${one.name}/${one.version}`, texts: found };
    });
}

function npmPackages() {
  return Object.entries(JSON.parse(readFileSync("package-lock.json", "utf8")).packages)
    .filter(([path, info]) => path !== "" && !info.dev && !info.devOptional)
    .map(([path, info]) => {
      const name = path.replace(/^.*node_modules\//, "");
      return { name, version: info.version, licence: info.license, source: `https://www.npmjs.com/package/${name}/v/${info.version}`, texts: licenceFiles(path) };
    });
}

const all = [...rustPackages(), ...npmPackages()];
if (target.includes("windows")) {
  // Fetched by scripts/llama.mjs, a program of its own beside the app.
  all.push(
    { name: "llama.cpp, with the parts inside it", version: "b13368", licence: "MIT AND Apache-2.0 AND BSD-2-Clause AND BSD-3-Clause", source: "https://github.com/ggml-org/llama.cpp", texts: [kept("llama.txt")] },
    { name: "Microsoft Visual C++ runtime", version: "from the build tools", licence: "Microsoft Distributable Code", source: "https://visualstudio.microsoft.com/license-terms/", texts: [kept("msvc-runtime.txt")] },
  );
  // Fetched by scripts/speech.mjs.
  all.push(
    { name: "sherpa-onnx, with the parts inside it and Silero VAD", version: "2.0.4", licence: "Apache-2.0 AND MIT AND BSD-2-Clause AND BSD-3-Clause AND MPL-2.0", source: "https://github.com/k2-fsa/sherpa-onnx (Eigen: https://gitlab.com/libeigen/eigen)", texts: [kept("sherpa-onnx.txt")] },
    { name: "ONNX Runtime, with the parts inside it", version: "1.28.2", licence: "MIT and others", source: "https://github.com/microsoft/onnxruntime", texts: [kept("onnxruntime.txt")] },
  );
  all.push({ name: "Microsoft Edge WebView2 SDK (loader)", version: "in webview2-com-sys", licence: "BSD-3-Clause", source: "https://www.nuget.org/packages/Microsoft.Web.WebView2", texts: [kept("webview2-sdk.txt")] });
}
// Built by scripts/tesseract.mjs, a program of its own beside the app.
all.push(
  { name: "Tesseract", version: "5.5.6", licence: "Apache-2.0", source: "https://github.com/tesseract-ocr/tesseract", texts: [kept("tesseract.txt")] },
  { name: "Tesseract language data", version: "tessdata_fast 8816944", licence: "Apache-2.0", source: "https://github.com/tesseract-ocr/tessdata_fast", texts: [kept("tesseract.txt")] },
  // Inside the app, for reports as PDF.
  { name: "Noto Sans", version: "from notofonts.github.io", licence: "OFL-1.1", source: "https://github.com/notofonts/latin-greek-cyrillic", texts: [font("LICENSE-NotoSans.txt")] },
  { name: "Noto Sans Devanagari", version: "from notofonts.github.io", licence: "OFL-1.1", source: "https://github.com/notofonts/devanagari", texts: [font("LICENSE-NotoSansDevanagari.txt")] },
  { name: "Leptonica", version: "1.87.0", licence: "BSD-2-Clause", source: "https://github.com/DanBloomberg/leptonica", texts: [kept("leptonica.txt")] },
);
all.sort((a, b) => a.name.localeCompare(b.name, "en"));

const without = all.filter((one) => one.texts.length === 0);
if (without.length > 0) {
  console.error(`No licence text for: ${without.map((one) => `${one.name} ${one.version}`).join(", ")}`);
  process.exit(1);
}

// Many packages share the same text, so each text is printed once with everything it belongs to.
const groups = new Map();
for (const one of all) {
  for (const text of one.texts) {
    const clean = text.replaceAll("\r", "").trim();
    const key = clean.replace(/\s+/g, " ");
    if (!groups.has(key)) groups.set(key, { text: clean, names: [] });
    groups.get(key).names.push(`${one.name} ${one.version}`);
  }
}
const list = (file, pattern) => [...readFileSync(file, "utf8").matchAll(pattern)].map(([, ...found]) => found);

/** The models are not inside Nearfold. They are read from the lists the app offers, so that none is forgotten. */
function models() {
  const speech = list("crates/speech/src/models.rs", /name: "([^"]+)",\s*language: "[^"]+",\s*maker: "([^"]+)",\s*licence: "([^"]+)"/g);
  const answers = list("src-tauri/src/ai.rs", /maker: "([^"]+)",\s*file: "([^"]+)",\s*licence: "([^"]+)"/g).map(([maker, file, licence]) => [file, maker, licence]);
  if (speech.length < 2 || answers.length < 4) throw new Error("The lists of models were not found in the source.");
  return [...answers, ...speech].map(([name, maker, licence]) => `  ${name}, by ${maker}: ${licence}`).join("\n");
}
const mozilla = all.filter((one) => one.licence.includes("MPL-2.0"));
const line = "=".repeat(78);
const report = [
  "Nearfold contains the software listed here. Nearfold itself is available under the MIT licence or the\nApache License 2.0, at your choice.",
  `These parts are covered by the Mozilla Public License 2.0. Nearfold uses them unchanged. Their source code is at:\n${mozilla.map((one) => `  ${one.name} ${one.version}: ${one.source}`).join("\n")}`,
  "SQLite is in the public domain: https://www.sqlite.org/copyright.html\nThe Rust standard library is available under MIT or Apache-2.0: https://github.com/rust-lang/rust",
  `Everything, with its licence:\n${all.map((one) => `  ${one.name} ${one.version}: ${one.licence}`).join("\n")}`,
  ...(target.includes("windows") ? [`These models are not inside Nearfold. It downloads one only when you ask, under its own licence:\n${models()}\n\nThe licence of Supertonic 3, with its rules for use:\n\n${kept("supertonic-3.txt").trim()}`] : []),
  ...[...groups.values()].map(({ text, names }) => `${line}\n${names.join(", ")}\n${line}\n\n${text}`),
].join("\n\n");
mkdirSync(dirname(output), { recursive: true });
// Windows Notepad and every Linux reader understand plain UTF-8 with this line end.
writeFileSync(output, `${report}\n`);
console.log(`${all.length} parts, ${groups.size} licence texts: ${output}`);
