// Runs every check and reports all failures, not only the first. Usage: npm run check
import { spawn } from "node:child_process";
import { delimiter, join, resolve } from "node:path";
import { homedir } from "node:os";

const programs = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");

// Independent and light, so they run together.
const light = [
  ["Rust format", "cargo fmt --all --check"],
  ["TypeScript types", "npm run --silent typecheck"],
  ["Interface lint", "npm run --silent lint"],
  ["Interface tests", "npm run --silent test:ui"],
  ["npm licences", "npm run --silent licenses"],
  ["npm advisories", "npm audit"],
  ["Licence texts", "node scripts/notices.mjs"],
  // The Rust app embeds the built interface, so this must finish before the Rust checks.
  ["Interface build", "npm run --silent build:ui"],
];
// These share Cargo's build folder and use every core, so they run one at a time.
const heavy = [
  ["Rust licences and advisories", "cargo deny --locked check"],
  ["Rust lint", "cargo clippy --workspace --all-targets --locked -- -D warnings"],
  ["Rust tests", "cargo test --workspace --locked --no-fail-fast"],
  ["Document programs", "cargo build --locked -p nearfold-extract-worker -p nearfold-extract-pdf --bins"],
  // Downloads the public source of Tesseract once and builds it, which takes some minutes the first time.
  ["Reader for scanned pages", `node scripts/tesseract.mjs "${programs}"`],
  ["Scanned pages", "cargo test --locked -p nearfold-extract-pdf --test ocr -- --ignored"],
  ["Documents, end to end", "cargo test --locked -p nearfold -- --ignored"],
];

// A terminal opened before Rust was installed does not have Cargo on its path yet.
const env = { ...process.env };
const pathName = Object.keys(env).find((name) => name.toUpperCase() === "PATH") ?? "PATH";
env[pathName] = `${env[pathName] ?? ""}${delimiter}${join(homedir(), ".cargo", "bin")}`;

env.NEARFOLD_TESSERACT = join(programs, `nearfold-tesseract${process.platform === "win32" ? ".exe" : ""}`);
env.NEARFOLD_TESSDATA = join(programs, "tessdata");

let failures = 0;

function run([name, command]) {
  return new Promise((done) => {
    const started = Date.now();
    let output = "";
    const child = spawn(command, { shell: true, env });
    child.stdout.on("data", (data) => (output += data));
    child.stderr.on("data", (data) => (output += data));
    child.on("close", (code) => {
      const seconds = ((Date.now() - started) / 1000).toFixed(1);
      console.log(`${code === 0 ? "pass" : "FAIL"}  ${name} (${seconds} s)`);
      if (code !== 0) {
        failures += 1;
        console.log(`      ${command}\n${output}`);
      }
      done();
    });
  });
}

await Promise.all(light.map(run));
for (const check of heavy) await run(check);

console.log(failures === 0 ? "\nAll checks passed." : `\n${failures} failed.`);
process.exit(failures === 0 ? 0 : 1);
