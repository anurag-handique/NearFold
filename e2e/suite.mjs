// Uses the real app like a person: presses what is on the screen, and looks at what it then shows and at the disk.
// Usage: node suite.mjs <folder of made-up files> <folder for results> [only these, as a regular expression]
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, statSync, writeFileSync, appendFileSync } from "node:fs";
import { join, sep } from "node:path";
import { connect, pick, windows } from "./system.mjs";
import { sleep } from "./ui.mjs";

const [files, out, only] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const ui = await connect();
const at = (...parts) => join(files, ...parts);
const results = [];
const wanted = only && new RegExp(only);
const must = (right, what) => { if (!right) throw new Error(`not so: ${what}`); };
async function test(name, run) {
  if (wanted && !wanted.test(name)) return;
  const started = Date.now();
  let problem = null;
  try { await run(); } catch (error) { problem = error.message; }
  const seconds = ((Date.now() - started) / 1000).toFixed(1);
  results.push({ name, ok: !problem, problem, seconds });
  console.log(`${problem ? "FAIL" : "pass"}  ${name} (${seconds} s)${problem ? `\n        ${problem}` : ""}`);
  if (problem) {
    const file = name.replace(/[^\w-]+/g, "_").slice(0, 50);
    await ui.shot(join(out, `${file}.png`)).catch(() => {});
    writeFileSync(join(out, `${file}.txt`), await ui.text().catch(String));
    if (name.startsWith("first start")) { console.log("Nothing else can be tried."); process.exit(1); }
    for (let i = 0; i < 3; i += 1) await ui.keys("escape").catch(() => {});
  }
}
/** Every file with its contents, to see what changed on the disk. */
const disk = (folder) => Object.fromEntries(readdirSync(folder, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => {
  const path = join(e.parentPath, e.name); return [path.slice(folder.length + 1).replaceAll(sep, "/"), createHash("sha1").update(readFileSync(path)).digest("hex")]; }));
const query = (text, more = {}) => ({ text, sort: "name", descending: false, limit: 100, ...more });
export { appendFileSync, execFileSync, existsSync, renameSync, rmSync, statSync };
await (await import("./steps.mjs")).default({ ui, test, must, at, files, out, disk, pick, query, sleep, windows });
writeFileSync(join(out, "results.json"), JSON.stringify(results, null, 1));
const bad = results.filter((r) => !r.ok);
console.log(`\n${results.length - bad.length} of ${results.length} passed.${bad.length ? ` Failed:\n${bad.map((r) => `- ${r.name}: ${r.problem}`).join("\n")}` : ""}`);
if (process.env.QUIT) await ui.quit().catch(() => {});
process.exit(bad.length ? 1 : 0);
