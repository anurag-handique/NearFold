// Records whether a test copy of the app uses the network, on Windows. How to run it and what it can see:
// docs/NETWORK.md
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [exe, seed, folder, minutes = "10", report = "network-report.json"] = process.argv.slice(2);
if (!folder) {
  console.error("Usage: node scripts/network/check.mjs <test app> <seed example> <made-up folder> [idle minutes] [report]");
  process.exit(1);
}
const here = fileURLToPath(new URL(".", import.meta.url));
const identity = JSON.parse(readFileSync(join(here, "test-identity.json"), "utf8")).identifier;
// Never the person's own index: only a copy built with the test identity is started.
if (!readFileSync(exe).includes(identity)) throw new Error("That app was not built with scripts/network/test-identity.json.");
const data = join(process.env.LOCALAPPDATA, identity);
if (existsSync(data)) throw new Error(`Left from an earlier run, delete it first: ${data}`);

const PORT = 9333;
/** Typed into the search box. It must never be in anything that is sent. */
const SEARCHED = "quillfeather ledger";
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const work = mkdtempSync(join(tmpdir(), "nearfold-network-"));
const log = join(work, "web.json");
const sockets = join(work, "sockets.json");
const notes = [];
const began = Date.now();
const note = (what) => {
  notes.push({ at: Math.round((Date.now() - began) / 100) / 10, what });
  console.log(`${notes.at(-1).at} s  ${what}`);
};

const seeded = spawnSync(seed, [data, resolve(folder)], { stdio: "inherit" });
if (seeded.status !== 0) throw new Error("The test index was not made.");

const watch = spawn(
  "powershell",
  ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(here, "watch.ps1"), "-Exe", resolve(exe), "-Out", sockets, "-MaxMinutes", `${Number(minutes) + 10}`],
  {
    env: {
      ...process.env,
      // The web component's own record of everything its network code does, and a door for this script.
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--log-net-log="${log}" --net-log-capture-mode=Everything --remote-debugging-port=${PORT}`,
    },
  },
);
let said = "";
watch.stdout.on("data", (text) => (said += text));
watch.stderr.on("data", (text) => process.stderr.write(text));
const finished = new Promise((done) => watch.once("exit", done));

let page;
for (let i = 0; i < 300 && !page; i += 1) {
  await wait(100);
  const pages = await fetch(`http://127.0.0.1:${PORT}/json`).then((answer) => answer.json()).catch(() => []);
  page = pages.find((one) => one.type === "page" && one.url.includes("tauri.localhost"));
}
const app = Number(/started (\d+)/.exec(said)?.[1]);
// Whatever goes wrong, the test copy does not stay open.
process.once("exit", () => spawnSync("taskkill", ["/PID", `${app}`, "/F"], { stdio: "ignore" }));
if (!page) throw new Error("The app's window did not open.");
note("the window is open");

const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((done) => socket.addEventListener("open", done, { once: true }));
const waiting = new Map();
let last = 0;
socket.addEventListener("message", ({ data: text }) => {
  const message = JSON.parse(text);
  waiting.get(message.id)?.(message);
  waiting.delete(message.id);
});
const run = async (expression) => {
  last += 1;
  const id = last;
  const answer = await new Promise((done) => {
    waiting.set(id, done);
    socket.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
  });
  if (answer.result.exceptionDetails) throw new Error(JSON.stringify(answer.result.exceptionDetails));
  return answer.result.result.value;
};
const call = (command, values = {}) => run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(values)})`);
const jobsDone = async () => {
  for (;;) {
    const { items } = await call("list_scan_jobs");
    if (!items.some((job) => ["running", "queued"].includes(job.state))) return items[0];
    await wait(200);
  }
};
const dialog = (file) =>
  new Promise((done) => {
    const helper = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(here, "dialog.ps1"), "-AppId", `${app}`, ...(file ? ["-File", file] : [])]);
    let answer = "";
    helper.stdout.on("data", (text) => (answer += text));
    helper.once("exit", () => done(answer.trim()));
  });

const [root] = await call("list_roots");
await call("start_scan", { rootId: root.id });
note(`scan: ${(await jobsDone()).state}`);
await call("start_scan", { rootId: root.id });
note(`rescan: ${(await jobsDone()).state}`);
for (const query of ["report", "a", "photo 2024", SEARCHED]) {
  await run(`(() => { const box = document.querySelector("input"); box.focus(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(box, ${JSON.stringify(query)}); box.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await wait(400);
}
note("typed four searches");
await call("find_duplicates");
note(`copies: ${(await jobsDone()).state}`);
for (const key of ["1", "2", "3", "4", "5"]) {
  await run(`document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "${key}", code: "Digit${key}", ctrlKey: true, bubbles: true }))`);
  await wait(400);
}
note("opened each screen");

// Opening comes first, so that Windows suggests the same made-up folder for saving.
const file = join(resolve(folder), "settings to import.json");
writeFileSync(file, JSON.stringify({ format: "nearfold-settings", version: 1, settings: { "appearance.theme": "dark" } }));
const [preview, opened] = await Promise.all([call("choose_import"), dialog(file)]);
if (preview) await call("apply_import", { importId: preview.id, allowWeaker: false });
note(`import: ${opened}, ${preview ? "applied" : "nothing chosen"}`);
const [saved, pressed] = await Promise.all([call("export_settings", { withRules: false }), dialog()]);
note(`export: ${pressed}, ${saved ? "saved" : "not saved"}`);

note(`idle for ${minutes} minutes`);
await wait(Number(minutes) * 60_000);
note("closing");
socket.close();
spawnSync("powershell", ["-NoProfile", "-Command", `[void](Get-Process -Id ${app}).CloseMainWindow()`]);
await finished;

const seen = JSON.parse(readFileSync(sockets, "utf8").replace(/^\uFEFF/, ""));
const result = { when: new Date().toISOString(), notes, ...seen, web: readWebLog(log) };
// This script talks to the window through one port on this PC, which the app does not have without it.
result.sockets = seen.sockets.filter(({ what }) => !what.startsWith("msedgewebview2.exe tcp") || !what.includes("127.0.0.1"));
result.socketsOfThisCheck = seen.sockets.length - result.sockets.length;
mkdirSync(resolve(report, ".."), { recursive: true });
writeFileSync(report, `${JSON.stringify(result, null, 2)}\n`);
rmSync(work, { recursive: true, force: true });
console.log(JSON.stringify({ ...result, notes: undefined }, null, 2));

function count(list, what) {
  list[what] = (list[what] ?? 0) + 1;
}

/** Names, addresses and pages that the web component's network code dealt with. */
function readWebLog(path) {
  let text = readFileSync(path, "utf8").trimEnd();
  // It has no proper end when the program was stopped.
  if (!text.endsWith("}")) text = `${text.replace(/,$/, "")}]}`;
  const { constants, events } = JSON.parse(text);
  const names = Object.fromEntries(Object.entries(constants.logEventTypes).map(([name, id]) => [id, name]));
  const found = { events: events.length, requests: {}, lookups: {}, connections: {}, sent: { pieces: 0, bytes: 0, withNamesOrSearches: 0 } };
  const secret = [SEARCHED, SEARCHED.split(" ")[0], basename(resolve(folder)), "nearfold"].map((word) => word.toLowerCase());
  for (const { type, phase, params } of events) {
    const name = names[type];
    if (phase === constants.logEventPhase.PHASE_END || !params) continue;
    if (name.endsWith("BYTES_SENT") && params.bytes) {
      // Encrypted connections are recorded before they are encrypted. Compressed text would not be recognised.
      const bytes = Buffer.from(params.bytes, "base64");
      const words = decodeURIComponent(bytes.toString("latin1").toLowerCase().replaceAll(/%(?![0-9a-f]{2})/g, "").replaceAll(/%[89a-f][0-9a-f]/g, ""));
      found.sent.pieces += 1;
      found.sent.bytes += bytes.length;
      if (secret.some((word) => words.includes(word) || words.includes(word.replaceAll(" ", "+")))) found.sent.withNamesOrSearches += 1;
    }
    if (name === "URL_REQUEST_START_JOB" && params.url) {
      const url = new URL(params.url);
      count(found.requests, `${url.protocol}//${url.host}${url.pathname.split("/").slice(0, 3).join("/")}`);
    } else if (name.startsWith("HOST_RESOLVER") && params.host) count(found.lookups, String(params.host));
    else if (/^(TCP|UDP)_CONNECT(_ATTEMPT)?$/.test(name) && params.address) count(found.connections, `${name.slice(0, 3)} ${params.address}`);
  }
  return found;
}
