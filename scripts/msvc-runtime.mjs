// Microsoft's C++ runtime, which official builds of other programs need and do not bring.
import { execFileSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { join, resolve } from "node:path";

const RUNTIME = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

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

/** Puts it next to the programs in this folder. */
export function copyRuntime(folder) {
  const runtime = findRuntime();
  for (const name of RUNTIME) copyFileSync(join(runtime, name), join(folder, name));
}
