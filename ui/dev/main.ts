// The interface in a browser with made-up files: `npm run dev:ui`, then open /dev/.
// Add ?new for the first run, ?files=100000 for a long list, ?offline for a missing drive,
// ?copies for a finished check for copies, ?organise for moving files, or ?import for a file with settings to import.
import { start } from "../src/app/start";
import { SampleCore, fail } from "../tests/sample-core";

const options = new URLSearchParams(location.search);
const files = Number(options.get("files") ?? 400);
const core = new SampleCore({
  folders: options.has("new") ? [] : ["D:\\Documents", "C:\\Users\\Asha\\Downloads", "E:\\Backup"],
  files,
  speed: Number(options.get("speed") ?? files / 40),
});
if (options.has("copies")) core.checkedMs = Date.now();
if (options.has("organise")) {
  core.organise = true;
  const names = core.files.filter((file) => file.displayFolder === core.roots[1]?.displayPath).map((file) => file.name);
  core.taken = new Set(names.slice(2, 4));
}
if (options.has("import")) {
  core.importFile = {
    settings: { "appearance.density": "compact", "performance.mode": "eco", "scan.skipHidden": "off" },
    rules: [{ kind: "extension", pattern: "bak" }],
  };
}
if (options.has("offline")) core.disconnect("E:\\Backup");
for (const [key, value] of options) if (key in core.settings) core.settings[key] = value;
const failure = options.get("fail");
if (failure === "damaged") {
  core.listRoots = () =>
    Promise.reject(
      fail("INDEX_DAMAGED", "The index is damaged. Your files are not affected. Rebuild the index to go on."),
    );
}
if (failure === "search") {
  core.searchFiles = () => Promise.reject(fail("UNAVAILABLE", "The index is busy. Try again."));
}
start(core);
