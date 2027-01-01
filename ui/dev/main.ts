// The interface in a browser with made-up files: `npm run dev:ui`, then open /dev/.
// Add ?new for the first run, ?files=100000 for a long list, ?offline for a missing drive,
// ?copies for a finished check for copies, ?organise for moving files, ?import for a file with settings to import,
// ?setup for the profile and password, which ?new shows too, with &hello for Windows Hello, ?voice for talking, ?vault for a vault, with &locked for the lock screen, or ?texts for
// documents whose text can be searched, ?ai for AI models and a question, with &nothing for no answer or &about for a question about Nearfold, &general for general knowledge, with &downloads for two models on their way, ?storage for a storage history and suggestions, ?graph for the graph and code, or ?library for tags, collections, saved searches and similar files.
import { start } from "../src/app/start";
import { SampleCore, fail } from "../tests/sample-core";

/** A part of what the app says about itself. */
const ABOUT = "I work with the files in the folders you add. I can:\n• find files by name, and search the text inside them\n• answer questions from your documents and show the source\nEverything stays on this PC.";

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
if (options.has("ai")) {
  core.giveAi("Gemma 4 E2B", "nomic-embed-text-v2-moe");
  core.write("Invoice-0412-Harbour-Print.pdf", "Payment is due within thirty days of the date above.");
  core.write("notes.md", "Ask Harbour Print about the late payment before Friday.");
  Object.assign(core.settings, { "search.meaning": "on", "assistant.on": "on" });
  core.prepared = 2;
  core.meanings.set("deadline", "payment");
  const file = core.files.find(({ name }) => name === "Invoice-0412-Harbour-Print.pdf");
  const place = { kind: "page", number: 1, label: null, confidence: null, inside: null } as const;
  if (options.has("general")) {
    core.reply = { state: "answered", general: true, statements: [{ text: "Paris.", sources: [] }] };
  } else if (options.has("about")) {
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
if (options.has("voice")) {
  core.addVoice();
  core.settings["voice.on"] = "on";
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
if (options.has("hello")) core.hello = "ready";
if (options.has("vault")) {
  core.vault = {
    ...core.vault,
    state: "open",
    folder: "D:\\Safe\\Nearfold vault",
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
start(core);
