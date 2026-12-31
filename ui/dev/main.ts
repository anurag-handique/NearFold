// The interface in a browser with made-up files: `npm run dev:ui`, then open /dev/.
// Add ?new for the first run, ?files=100000 for a long list, ?offline for a missing drive,
// ?copies for a finished check for copies, ?import for a file with settings to import, or ?texts for
// documents whose text can be searched.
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
if (options.has("texts")) {
  core.write(
    "Invoice-0412-Harbour-Print.pdf",
    "Harbour Print\nInvoice 0412\nFor 250 brochures, folded, on recycled paper.",
    "Payment is due within thirty days of the date above. After that, we may add interest for late payment.\n\nPlease quote the invoice number with your payment.",
    "Harbour Print keeps the printing plates for one year, so a second order costs less.",
  );
  core.write("notes.md", "Ask Harbour Print about the late payment before Friday.");
  core.write("Site-plan-A1.pdf", "Payment stages follow the site plan: foundations, walls, roof.");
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
// Any other question to the core by its name, such as ?fail=getStorageSummary. "wait" instead of "fail" never answers.
for (const [option, answer] of [
  ["fail", () => Promise.reject(fail("UNAVAILABLE", "The index is busy. Try again."))],
  ["wait", () => new Promise(() => {})],
] as const) {
  const name = options.get(option);
  if (name && typeof Reflect.get(core, name) === "function") Reflect.set(core, name, answer);
}
start(core);
