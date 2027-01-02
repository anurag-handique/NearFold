// The interface in a browser with made-up files: `npm run dev:ui`, then open /dev/.
// Add ?new for the first run, ?empty for no folders, ?files=100000 for a long list, ?offline for a missing drive,
// ?copies for a finished check for copies, ?organise for moving files, ?import for a file with settings to import,
// ?setup for the profile and password, which ?new shows too, with &hello for Windows Hello, ?voice for talking, ?vault for a vault, with &locked for the lock screen, or ?texts for
// documents whose text can be searched, ?ai for AI models and a question, with &nothing for no answer or &about for a question about Neofile, &general for general knowledge, with &downloads for two models on their way, ?storage for a storage history and suggestions, ?graph for the graph and code, or ?library for tags, collections, saved searches and similar files.
import { start } from "../src/app/start";
import { SampleCore, fail } from "../tests/sample-core";

/** A part of what the app says about itself. */
const ABOUT = "I work with the files in the folders you add. Here is what I can do:\n1. Find files: by name, or by the text inside them\n2. Answer questions: from your documents, with the source\n3. Summarise: a file or a whole folder\n4. Clean up: find exact copies, large files and old files\n5. Keep track: your newest file of a kind, and dates that come up\n6. Organise: suggest names and folders, and move files after you approve\n7. Talk: listen to you, and read answers aloud\nEverything stays on this PC.";

const options = new URLSearchParams(location.search);
const files = Number(options.get("files") ?? 400);
const core = new SampleCore({
  folders: options.has("new") || options.has("empty") ? [] : ["D:\\Documents", "C:\\Users\\Asha\\Downloads", "E:\\Backup"],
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
// Code files, for how the text of them is shown.
if (options.has("code")) {
  const samples = {
    "settings.xml":
      '<?xml version="1.0" encoding="utf-8"?>\n<!-- Written by the app.\n     Change it in Settings. -->\n<settings version="3">\n\t<language id="en">English</language>\n\t<window width="1280" height="800" />\n\t<folders>\n\t\t<folder path="D:\\Documents" watch="true" />\n\t</folders>\n</settings>\n',
    "index.html":
      '<!doctype html>\n<html lang="en">\n  <head>\n    <title>Harbour Print</title>\n    <link rel="stylesheet" href="site.css">\n  </head>\n  <body>\n    <h1 class="title">Brochures, folded</h1>\n    <p>Call us before <b>Friday</b>.</p>\n  </body>\n</html>\n',
    "report.py":
      '"""Adds up the invoices."""\nimport csv\n\n\ndef total(path: str) -> float:\n    # Empty amounts count as nothing.\n    with open(path) as file:\n        return sum(float(row["amount"] or 0) for row in csv.DictReader(file))\n\n\nif __name__ == "__main__":\n    print(total("invoices.csv"))\n',
    "package.json":
      '{"name":"harbour","version":"1.4.0","private":true,"scripts":{"build":"vite build","test":"vitest run"},"dependencies":{"react":"19.2.0","react-dom":"19.2.0"},"description":"All of this file is on one line, as tools often write it, and it is longer than the pane is wide."}',
  };
  Object.entries(samples).forEach(([name, text], index) => {
    Object.assign(core.files[index] ?? {}, { name, extension: name.split(".")[1] });
    core.write(name, text);
  });
}
if (options.has("ai") && (options.has("new") || options.has("empty"))) {
  // For the first run and the start page: the AI programs are there, and no model yet.
  core.documents = new Map();
  core.giveAi();
} else if (options.has("ai")) {
  core.giveAi("Gemma 4 E2B", "nomic-embed-text-v2-moe");
  core.write("Invoice-0412-Harbour-Print.pdf", "Payment is due within thirty days of the date above.");
  core.write("notes.md", "Ask Harbour Print about the late payment before Friday.");
  Object.assign(core.settings, { "search.meaning": "on", "assistant.on": "on" });
  core.prepared = 2;
  core.meanings.set("deadline", "payment");
  const file = core.files.find(({ name }) => name === "Invoice-0412-Harbour-Print.pdf");
  const place = { kind: "page", number: 1, label: null, confidence: null, inside: null } as const;
  if (options.has("about")) {
    core.reply = { state: "answered", about: true, model: null, statements: [{ text: ABOUT, sources: [] }] };
  } else if (file) {
    core.reply = options.has("nothing")
      ? { state: "notEnough", why: "not_in_passages", closest: [{ passageId: 1, file, place, quote: "The closest line of the document." }] }
      : {
          state: "answered",
          statements: [{ text: "The invoice must be paid within thirty days.", sources: [1] }],
          sources: [{ number: 1, passageId: 1, file, place, quote: "Payment is due within thirty days of the date above." }],
        };
  }
}
if (options.has("move")) {
  // Several files fit, then there is a plan. Needs ?ai.
  core.organise = true;
  core.settings["assistant.suggestChanges"] = "ask";
  const envs = core.files.slice(0, 3).map((file) => ({ ...file, name: ".env", extension: "" }));
  core.reply = {
    state: "answered",
    statements: [{ text: "I found 3 files for “.env”. Which one do you want to work with?", sources: [] }],
    files: envs.map((file) => ({ file, day: null, meaning: null, line: "" })),
  };
  core.outcome = (task) => {
    const fits = core.files.slice(0, 3).map((file) => ({ ...file, name: ".env" }));
    if (task.kind !== "request" || (!task.fileIds && !task.aboutId)) return { kind: "which", files: fits, folders: [], more: false };
    const item = { number: 0, name: ".env", folder: "Website", newFolder: "Website/ENV", newName: ".env", renamed: false, problem: null };
    return { kind: "changes", plan: core.makePlan("D:\\Documents", [item]), newFolder: "ENV", needed: true };
  };
}
if (options.has("voice")) {
  core.addVoice();
  core.settings["voice.on"] = "on";
  // Somebody seems to speak: the sound goes up and down, and a word comes every third of a second.
  const words = "Find the electricity bill from October and tell me how much it was".split(" ");
  let said = 0;
  core.voiceLevel = async () => (core.microphone === "open" ? Math.round(Math.abs(Math.sin(Date.now() / 230) * Math.sin(Date.now() / 710)) * 90) : 0);
  core.hearSoFar = async () => {
    said = said < words.length ? said + 1 : said;
    return words.slice(0, said).join(" ") + (said < words.length ? "…" : "");
  };
  if (options.has("about")) core.heard = { text: "What can you do?", words: "What can you do?", about: ABOUT };
}
if (options.has("downloads") && core.ai) {
  // Two models at once, slowly. Needs ?ai.
  core.addedShare = 0.002;
  for (const [index, model] of core.ai.models.filter(({ here }) => !here).concat(core.ai.models.slice(0, 1)).entries()) {
    model.here = false;
    model.partial = model.size * (index === 0 ? 0.42 : 0.07);
    await core.downloadModel(model.id);
  }
}
if (options.has("new") || options.has("setup")) core.profile = null;
if (options.has("empty")) core.settings["general.welcomeDone"] = "on";
if (options.has("hello")) core.hello = "ready";
if (options.has("vault")) {
  core.vault = {
    ...core.vault,
    state: "open",
    folder: "D:\\Safe\\Neofile vault",
    confirmed: true,
    items: [
      { id: "a", name: "Passport scan.pdf", from: "D:\\Documents\\Passport scan.pdf", size: 1_840_000, addedMs: 0, there: true },
      { id: "b", name: "Lease.txt", from: "D:\\Documents\\Home\\Lease.txt", size: 4096, addedMs: 0, there: true },
    ],
    appLock: true,
    appHello: options.has("hello"),
  };
  if (options.has("locked")) core.appLocked = true;
}
if (options.has("graph")) {
  core.write("notes.md", "Rent for Harbour Print is due on 5 March 2099.");
  const [file, ...more] = core.files.slice(0, 9);
  if (file) {
    const evidence = { file, line: "Rent for Harbour Print is due on 5 March 2099." };
    const middle = { kind: "name", of: "organisation", key: "harbour print" } as const;
    core.entities = { items: [{ key: middle.key, name: "Harbour Print", sure: true, files: 9 }], total: 1, cut: false };
    const nodes = [file, ...more].map(({ id, name }) => ({ point: { kind: "file", fileId: id } as const, label: name, step: 1 }));
    const dates = nodes.map(({ point }, at) => ({ point: { ...point, kind: "date", key: "1" } as const, label: `2026-0${at + 1}-05 due`, step: 2 }));
    core.graphs = [
      {
        nodes: [{ point: middle, label: "Harbour Print", step: 0 }, ...nodes, ...dates],
        edges: nodes.flatMap((_, at) => [
          { one: 0, other: at + 1, evidence, sure: true },
          { one: at + 1, other: at + 1 + nodes.length, evidence, sure: false },
        ]),
        cut: true,
      },
    ];
    const project = { folderId: 1, name: "lamp", displayPath: "D:\\Documents\\lamp", madeFor: ["rust" as const], inside: null };
    core.code = { projects: [{ ...project, files: 84, codeFiles: 61, configs: 4 }], outlined: 61, waiting: 0, cut: false };
    core.codeHits = [{ file, what: "struct", text: "LampConfig", inside: "settings", line: 8 }];
  }
}
if (options.has("library")) {
  // Tags, collections, a saved search and similar documents.
  const [first, second, third] = core.files.map(({ id }) => id);
  const receipts = await core.addGroup("tag", "receipts");
  const tax = await core.addGroup("collection", "Tax 2025");
  await core.addGroup("collection", "Office move");
  await core.setFileGroups(first ?? 0, [receipts, tax], ["urgent"], "Warranty runs until November 2027.");
  await core.setBookmark(first ?? 0, true);
  await core.setBookmark(third ?? 0, true);
  for (const id of [second, third]) await core.setFileGroups(id ?? 0, [tax], [], "");
  await core.saveSearch("Invoices this week", {
    text: "invoice",
    inside: false,
    meaning: false,
    type: "pdf",
    minSize: null,
    maxSize: null,
    period: "week",
    modifiedAfterMs: null,
    modifiedBeforeMs: null,
    rootId: null,
    sort: null,
    descending: false,
  });
  core.write("notes.md", "1. Goal", "The work ends in February.", "No paid services.");
  core.write("Invoice-template.docx", "1. Goal", "The work ends in March.", "No paid services.", "Risks: low-memory PCs.");
  core.similar = [
    ["notes.md", "Invoice-template.docx", 85],
    ["Site-plan-A1.pdf", "Internet-invoice-Jul.pdf", 100],
  ];
  for (const file of core.files.slice(3, 9)) file.modifiedMs = new Date(2021, 3, 9).getTime();
}
if (options.has("storage")) {
  for (const file of core.files.filter((_, index) => index % 3 === 0)) file.modifiedMs = new Date(2024, 3, 9).getTime();
  const gb = 1024 ** 3;
  core.history = {
    months: [3, 4, 5, 6, 7, 9, 10, 11, 12].map((month, index) => ({
      year: 2026,
      month,
      files: 900 + index * 100,
      bytes: (1.8 + index * 0.4) * gb,
      complete: month !== 10,
    })),
    folders: [
      { displayPath: "D:\\Documents", fromMs: Date.now() - 30 * 86_400_000, toMs: Date.now(), files: 84, bytes: 0.4 * gb, most: ["videos", 0.3 * gb] },
      { displayPath: "E:\\Backup", fromMs: Date.now() - 12 * 86_400_000, toMs: Date.now(), files: -6, bytes: -0.1 * gb, most: ["archives", -0.1 * gb] },
    ],
  };
  const some = (from: number, to: number) => core.files.slice(from, to).map(core.entry);
  core.suggest({ kind: "downloads" }, "Review your Downloads folder", "Files that have not changed for 90 days.", some(400, 405));
  core.suggest({ kind: "extraCopies" }, "Extra copies", "Groups of files with the same contents: 3. Counted at the last check for copies.", some(0, 3));
  core.suggest({ kind: "archive" }, "Archive candidates", "Folders in which nothing has changed for two years.", some(8, 9));
}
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
// Any other question to the core by its name, such as ?fail=getStorageSummary. "wait" instead of "fail" never answers.
for (const [option, answer] of [
  ["fail", () => Promise.reject(fail("UNAVAILABLE", "The index is busy. Try again."))],
  ["wait", () => new Promise(() => {})],
] as const) {
  const name = options.get(option);
  if (name && typeof Reflect.get(core, name) === "function") Reflect.set(core, name, answer);
}
// ?pictures draws a made-up page for every photo and PDF, because there are no files here.
if (options.has("pictures")) {
  core.getSmallPicture = async (fileId, side) => {
    const wide = fileId % 3 === 0;
    const canvas = new OffscreenCanvas(wide ? side : side * 0.7, wide ? side * 0.66 : side);
    const draw = canvas.getContext("2d")!;
    draw.fillStyle = wide ? `hsl(${(fileId * 47) % 360} 35% 55%)` : "#fff";
    draw.fillRect(0, 0, canvas.width, canvas.height);
    draw.fillStyle = "#8885";
    for (let line = 1; line < 12; line += 1) draw.fillRect(canvas.width * 0.12, (canvas.height * line) / 13, canvas.width * (0.5 + ((fileId + line) % 4) / 12), side / 50);
    return (await canvas.convertToBlob({ type: "image/jpeg" })).arrayBuffer();
  };
}
// ?titlebar shows the title bar of the Windows app.
if (options.has("titlebar")) Object.assign(globalThis, { isTauri: true });
start(core);
