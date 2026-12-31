// Puts the licences of the system libraries into the AppImage, and packs it again. The AppImage carries WebKitGTK, GTK and
// others from the Debian or Ubuntu system it was built on, several under the LGPL.
// Usage: node scripts/appimage.mjs  (after tauri made the AppImage; scripts/bundle.mjs does it)
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const bundles = resolve("target/release/bundle/appimage");
const only = (list, what) => {
  if (list.length !== 1) throw new Error(`One ${what} was expected in ${bundles}, not ${list.length}. Remove old ones first.`);
  return list[0];
};
const appDir = join(bundles, only(readdirSync(bundles).filter((name) => name.endsWith(".AppDir")), "AppDir"));
const image = join(bundles, only(readdirSync(bundles).filter((name) => name.endsWith(".AppImage")), "AppImage"));

const files = readdirSync(appDir, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile())
  .map((entry) => join(entry.parentPath, entry.name))
  .filter((path) => readFileSync(path).subarray(0, 4).equals(Buffer.from([0x7f, 0x45, 0x4c, 0x46])));

/** Every file the system's packages put somewhere, by its last part. */
const installed = new Map();
for (const list of readdirSync("/var/lib/dpkg/info").filter((name) => name.endsWith(".list"))) {
  for (const path of readFileSync(join("/var/lib/dpkg/info", list), "utf8").split("\n")) {
    const name = basename(path);
    if (!installed.has(name)) installed.set(name, []);
    installed.get(name).push({ path, owner: list.slice(0, -5) });
  }
}

const isFull = (path) => existsSync(path) && statSync(path).size > 0;
const OURS = /^(nearfold|AppRun)/;
const packages = new Map();
const unknown = [];
for (const file of files) {
  const name = basename(file);
  if (OURS.test(name)) continue;
  // The library is copied under the name of its link, such as libfoo.so.0, and the package holds libfoo.so.0.1.2.
  let owners = installed.get(name) ?? [];
  const real = owners.find(({ path }) => existsSync(path) && statSync(path).isFile());
  if (real) {
    const target = basename(realpathSync(real.path));
    owners = installed.get(target) ?? owners;
  }
  const owner = owners.find(({ path }) => isFull(path))?.owner;
  if (!owner) unknown.push(name);
  else packages.set(owner, [...(packages.get(owner) ?? []), name]);
}
if (unknown.length > 0) throw new Error(`No package is known for: ${unknown.join(", ")}`);
if (packages.size === 0) throw new Error("No system library was found in the AppImage.");

const field = (owner, format) => execFileSync("dpkg-query", ["-W", "-f", format, owner], { encoding: "utf8" });
const texts = new Map();
const lines = [];
for (const [owner, names] of [...packages].toSorted(([a], [b]) => a.localeCompare(b, "en"))) {
  const [name, version, source, sourceVersion] = field(owner, "${Package}\n${Version}\n${source:Package}\n${source:Version}").split("\n");
  const text = readFileSync(join("/usr/share/doc", name, "copyright"), "utf8").trim();
  lines.push(`  ${name} ${version}, from the source package ${source} ${sourceVersion}: ${[...new Set(names)].toSorted().join(", ")}`);
  texts.set(text, [...(texts.get(text) ?? []), name]);
}
// These texts name the common licences by their place on the system, which other systems do not have.
const common = [...new Set([...texts.keys()].flatMap((text) => [...text.matchAll(/\/usr\/share\/common-licenses\/([A-Za-z]+(?:-[\d.]*\d)?)/g)].map(([, name]) => name)))]
  .filter((name) => existsSync(`/usr/share/common-licenses/${name}`))
  .toSorted();
const system = /PRETTY_NAME="(.+)"/.exec(readFileSync("/etc/os-release", "utf8"))?.[1] ?? "a Debian system";
const line = "=".repeat(78);
const report = [
  `This AppImage carries the libraries listed here, unchanged, from ${system}. They are not part of Nearfold and have their own licences. The DEB package does not carry them.`,
  "Several are under the GNU Lesser General Public License. You may replace them: unpack the AppImage with --appimage-extract, exchange the file in usr/lib, and start AppRun.",
  "Their source code is offered by the makers of that system, for the versions named here: https://launchpad.net/ubuntu/+source for Ubuntu, https://snapshot.debian.org for Debian. If a version is no longer there, ask at https://github.com/anurag-handique/NearFold/issues",
  `The libraries:\n${lines.join("\n")}`,
  ...[...texts].map(([text, names]) => `${line}\n${names.join(", ")}\n${line}\n\n${text}`),
  ...common.map((name) => `${line}\n${name}, as named above by /usr/share/common-licenses/${name}\n${line}\n\n${readFileSync(`/usr/share/common-licenses/${name}`, "utf8").trim()}`),
].join("\n\n");
const licences = only(
  readdirSync(appDir, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile() && entry.name === "THIRD-PARTY-NOTICES.txt" && entry.parentPath.endsWith("licences")),
  "folder of licences",
).parentPath;
writeFileSync(join(licences, "LINUX-LIBRARIES.txt"), `${report}\n`);

// Packed again by the same tool that Tauri used.
const tools = resolve("target/.tauri");
const packer = join(tools, only(readdirSync(tools).filter((name) => /^linuxdeploy-plugin-appimage.*\.AppImage$/.test(name)), "packing tool"));
const again = join(bundles, "again");
rmSync(again, { recursive: true, force: true });
mkdirSync(again);
execFileSync(packer, ["--appimage-extract-and-run", "--appdir", appDir], { cwd: again, stdio: "inherit", env: { ...process.env, ARCH: "x86_64" } });
renameSync(join(again, only(readdirSync(again).filter((name) => name.endsWith(".AppImage")), "new AppImage")), image);
rmSync(again, { recursive: true });
console.log(`${packages.size} packages with ${files.length} programs and libraries are named in the AppImage.`);
