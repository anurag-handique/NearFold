// Installs Nearfold, puts something into its index, installs a newer version over it, and looks whether the index is
// still there and still opens. Then removes it. Only for a machine that is thrown away, because it uses the usual folders.
// Usage: node scripts/upgrade-test.mjs <older setup.exe> <newer setup.exe>
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as sleep } from "node:timers/promises";

if (process.platform !== "win32" || !process.env.GITHUB_ACTIONS) throw new Error("Only for GitHub's Windows machines. It would touch a real index.");
const [older, newer] = process.argv.slice(2).map((path) => resolve(path));
const local = process.env.LOCALAPPDATA;
const program = join(local, "Nearfold", "nearfold.exe");
const index = join(local, "io.github.anurag-handique.nearfold", "index.db");
const uninstaller = join(local, "Nearfold", "uninstall.exe");
const check = (right, what) => {
  if (!right) throw new Error(`Failed: ${what}`);
  console.log(`ok: ${what}`);
};
const version = () =>
  execFileSync("powershell", ["-NoProfile", "-Command", `(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Nearfold').DisplayVersion`], { encoding: "utf8" }).trim();
const install = (file) => {
  const { status } = spawnSync(file, ["/S"], { stdio: "inherit", timeout: 300_000 });
  check(status === 0 && existsSync(program), `${file} installs without questions`);
};
/** Opens the app until its index is there and quiet, and ends it. */
const open = async () => {
  const app = spawn(program, { stdio: "ignore" });
  let ended = false;
  app.on("exit", () => (ended = true));
  for (let second = 0; second < 60 && !existsSync(index); second += 1) await sleep(1000);
  await sleep(8000);
  check(!ended && existsSync(index), "the app stays open and has an index");
  return app;
};
const close = async (app) => {
  spawnSync("taskkill", ["/pid", String(app.pid), "/t", "/f"], { stdio: "ignore" });
  await sleep(3000);
};

check(!existsSync(index), "there is no index before");
install(older);
const first = version();
await close(await open());
const before = new DatabaseSync(index);
before.prepare("INSERT INTO saved_searches (name, search, in_folder) VALUES ('Kept over the update', '{}', 0)").run();
before.close();

// The second time with the app open, as it happens to people.
const running = await open();
install(newer);
await close(running);
check(version() !== first, `the version went from ${first} to ${version()}`);
await close(await open());
const after = new DatabaseSync(index, { readOnly: true });
check(after.prepare("SELECT count(*) AS found FROM saved_searches WHERE name = 'Kept over the update'").get().found === 1, "what was in the index is still there");
check(after.prepare("PRAGMA integrity_check").get().integrity_check === "ok", "the index is whole");
after.close();

check(existsSync(join(local, "Nearfold", "licences", "THIRD-PARTY-NOTICES.txt")), "the licences are installed");
spawnSync(uninstaller, ["/S"], { stdio: "inherit" });
for (let second = 0; second < 60 && existsSync(program); second += 1) await sleep(1000);
check(!existsSync(program), "the uninstaller removes the program");
check(existsSync(index), "the index stays unless its box is ticked");
