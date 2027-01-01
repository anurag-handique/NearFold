// What differs between Windows and Linux: starting the app, and the system's own dialogs.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { Cdp } from "./cdp.mjs";
import { Ui, sleep } from "./ui.mjs";
export const windows = process.platform === "win32";
const SESSION = windows ? `${process.env.RUNNER_TEMP ?? process.env.TEMP}\\nf-session` : "/tmp/nf-session";
export async function connect() {
  if (windows) return Cdp.attach(9222);
  const [base, session] = readFileSync(SESSION, "utf8").trim().split(" ");
  return session ? new Ui(base, session) : new Ui("http://127.0.0.1:4444", base);
}
export const save = (ui) => writeFileSync(SESSION, `${ui.base} ${ui.session}`);
/** Types a path into the dialog that is open, and confirms it. */
export async function pick(path) {
  if (!windows) {
    const answer = spawnSync("/home/user/e2e/pick.sh", [path], { encoding: "utf8" });
    if (answer.status) throw new Error(answer.stdout);
    return;
  }
  const answer = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", new URL("pick.ps1", import.meta.url).pathname.slice(1), path], { encoding: "utf8", timeout: 60_000 });
  if (answer.status) throw new Error(`dialog: ${answer.stdout}${answer.stderr}`);
  await sleep(500);
}
