// Makes the version for reviewing the organiser: a folder with the app and made-up files. That app keeps its
// index beside itself and refuses every folder except "Made-up files".
//
//   node scripts/organiser-trial.mjs            build and make the folder
//   node scripts/organiser-trial.mjs --files    only make the files again, as they were at first
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const folder = join(target, "organiser-trial");
const files = join(folder, "Made-up files");
const program = `nearfold${process.platform === "win32" ? ".exe" : ""}`;

const FIXTURES = join(root, "crates/extract-pdf/tests/fixtures");
/** Name, what is in it, and the day it was last changed. */
const FILES = [
  ["Electricity bill October.pdf", join(FIXTURES, "text.pdf"), "2026-10-04"],
  ["Rental agreement.pdf", join(FIXTURES, "text.pdf"), "2026-08-19"],
  ["Shopping list.txt", "Rice\nLentils\nTea\n", "2026-12-12"],
  ["Trip notes.md", "# Trip\n\nTrain at 07:40, platform 3.\n", "2026-11-02"],
  ["Monthly budget.csv", "Month,Spent\nOctober,18200\nNovember,17450\n", "2026-11-30"],
  ["Garden.jpg", join(FIXTURES, "photo.jpg"), "2026-08-07"],
  ["Screenshot.png", join(FIXTURES, "screen.png"), "2026-12-20"],
  ["Beep.wav", join(root, "crates/media-info/tests/fixtures/pcm.wav"), "2026-10-15"],
  // The name is taken in the folder where it would go, so the plan leaves it out at first.
  ["Letter.txt", "The newer letter.\n", "2026-12-01"],
  ["Documents/Letter.txt", "The older letter. It must stay exactly like this.\n", "2026-03-01"],
  // These have no clear home and stay.
  ["Start.lnk", "Not a real shortcut.\n", "2026-05-05"],
  ["script.py", 'print("hello")\n', "2026-06-11"],
  ["No type", "A file without a type.\n", "2026-07-21"],
];

if (!process.argv.includes("--files")) {
  const cli = join(root, "node_modules/@tauri-apps/cli/tauri.js");
  const built = spawnSync(process.execPath, [cli, "build", "--no-bundle", "--features", "organise-trial"], {
    cwd: root,
    stdio: "inherit",
  });
  if (built.status !== 0) process.exit(built.status ?? 1);
  mkdirSync(folder, { recursive: true });
  copyFileSync(join(target, "release", program), join(folder, program));
}
if (!existsSync(join(folder, program))) throw new Error("Build it first, without --files.");
// Only what this script made is taken away: the made-up files, and the index and list of moves about them.
for (const old of [files, join(folder, "index")]) rmSync(old, { recursive: true, force: true });
for (const [name, content, day] of FILES) {
  const path = join(files, name);
  mkdirSync(dirname(path), { recursive: true });
  if (existsSync(content)) copyFileSync(content, path);
  else writeFileSync(path, content);
  const when = new Date(`${day}T12:00:00`);
  utimesSync(path, when, when);
}
console.log(`Ready: ${join(folder, program)}`);
