import type { Core } from "../src/bridge/core";
import { languageOf } from "../src/features/files/code-language";
import type {
  AddedRoots,
  AiOutcome,
  AiModel,
  AiStatus,
  AiTask,
  AiWork,
  AppError,
  ArchivePage,
  ArchiveRow,
  AutomaticStatus,
  Category,
  Change,
  ChangeItem,
  ChosenModel,
  ContentHit,
  DuplicateGroup,
  ErrorCode,
  Exclusion,
  ExportChoices,
  FileDetails,
  FileGroup,
  FileRule,
  FileRules,
  FormerPlace,
  GroupKind,
  Hardware,
  ImportPreview, KeptTalk,
  MovePlan,
  PlanItem,
  PrivateFolder,
  Question,
  RecentFile,
  ReportFormat,
  Root,
  RuleChoices,
  RulePreview,
  RuleSuggestions,
  SavedChoices,
  SavedSearch,
  ScanError,
  ScanJob,
  SearchQuery,
  SortBy,
  SpaceItem,
  SpaceLevel,
  SpaceMap,
  StorageHistory,
  Suggestion,
  SuggestionEntry,
  SuggestionKind,
  TextPart,
} from "../src/bridge/types";
import { highlight } from "../src/shared/highlight";
import { SETTINGS } from "../src/shared/settings";
import { SampleVoice } from "./sample-voice";

/**
 * A stand-in for the Rust core, with made-up files. For tests and the development page only: the app
 * never imports it, and tests/build.test.ts checks that nothing from here is in the built interface.
 */
export const SAMPLE_MARKER = "neofile-sample-core";

export function fail(code: ErrorCode, message: string): AppError {
  return { code, message };
}

type SampleOptions = {
  folders?: readonly string[];
  /** Files in each folder. */
  files?: number;
  settings?: Record<string, string>;
  /** Files read per progress check. */
  speed?: number;
  scanned?: boolean;
  now?: number;
};

const PAGE = 100;
const within = (value: number, min = -Infinity, max = Infinity) => value >= min && value <= max;
const NAMES = [
  "Laptop-Invoice-2025.pdf",
  "Invoice-tracker.xlsx",
  "Invoice-0412-Harbour-Print.pdf",
  "invoice-scan-front.jpg",
  "Internet-invoice-Jul.pdf",
  "Invoice-template.docx",
  "invoices-2024.zip",
  "Week-06-slides.pptx",
  "Site-plan-A1.pdf",
  "team-offsite.mp4",
  "setup-tool.exe",
  "notes.md",
  "build.gradle",
  "LICENSE",
];
const FOLDERS = ["Invoices/2025", "Home/Bills", "", "Projects/Harbour refit/Drawings/Issued for construction/Rev C"];
const SKIPPED = [
  ["Tax-2023", "permission_denied"],
  ["Mail/Mail-export.pst", "in_use"],
  ["Shared-photos", "link_skipped"],
  ["Cloud archive", "cloud_only"],
] as const;

export function allSettings(changes: Record<string, string> = {}): Record<string, string> {
  const defaults = Object.entries(SETTINGS).map(([key, { fallback }]) => [key, fallback] as const);
  return { ...Object.fromEntries(defaults), ...changes };
}

const CATEGORIES: Record<string, Category> = { mp4: "videos", jpg: "images", zip: "archives", gradle: "code", exe: "other", "": "other" };
const category = ({ extension }: FileDetails): Category => CATEGORIES[extension] ?? "documents";

const sum = (files: readonly FileDetails[]) => ({
  files: files.length,
  bytes: files.reduce((total, file) => total + file.size, 0),
});

function archiveRow(name: string, row: Partial<ArchiveRow>): ArchiveRow {
  const extension = row.folder ? "" : name.slice(name.lastIndexOf(".") + 1);
  return { name, extension, folder: false, size: 0, files: 1, modified: "2026-05-20T16:30:00", note: null, ...row };
}

function keepOnly<T>(list: T[], keep: (one: T) => boolean): void {
  list.splice(0, list.length, ...list.filter(keep));
}

export class SampleCore extends SampleVoice implements Core {
  roots: Root[] = [];
  jobs: ScanJob[] = [];
  changesPage = 50;
  errors = new Map<number, ScanError[]>();
  files: FileDetails[] = [];
  settings: Record<string, string>;
  exclusions: Exclusion[] = [
    { id: 1, rootId: null, kind: "dir_name", pattern: "node_modules" },
    { id: 2, rootId: null, kind: "dir_name", pattern: ".git" },
    { id: 3, rootId: null, kind: "extension", pattern: "tmp" },
  ];
  /** What the next folder picker returns. Null is a cancelled picker. */
  /** What is picked each time. A list is several folders in one go. */
  picks: (string | readonly string[] | null)[] = ["D:\\Documents", "C:\\Users\\Asha\\Downloads", "E:\\Backup"];
  /** Every open and reveal, in order. */
  asked: string[] = [];
  readonly #filesPerRoot: number;
  readonly #speed: number;
  readonly #now: number;
  #ids = 100;
  #cancelled = 0;
  /** When copies were last looked for, and what stands for "the index was damaged". */
  checkedMs: number | null = null;
  notCompared = false;
  unexpected = new Map<string, string>();
  rebuilt = { rulesKept: true };

  constructor({ folders = [], files = 40, settings, speed = 40, scanned = true, now = Date.now() }: SampleOptions = {}) {
    super();
    this.settings = { ...(settings ?? allSettings()) };
    this.#filesPerRoot = files;
    this.#speed = speed;
    this.#now = now;
    for (const folder of folders) {
      const root = this.#add(folder);
      if (scanned) this.#finish(this.#begin(root));
    }
  }

  #add(displayPath: string): Root {
    this.#ids += 1;
    const root: Root = { id: this.#ids, displayPath, status: "ready", lastScanMs: null, files: 0, watched: false };
    this.roots.push(root);
    return root;
  }

  #isBusy = () => this.jobs.some((job) => job.finishedMs === null);

  /** The text of documents by file ID, one entry for each page. Null when documents are not read at all. */
  documents: Map<number, string[]> | null = null;

  /** Gives the first file with this name some pages of text. */
  write(name: string, ...pages: string[]): void {
    const file = this.files.find((each) => each.name === name);
    if (!file) throw fail("NOT_FOUND", name);
    this.documents ??= new Map();
    this.documents.set(file.id, pages);
    file.text = { problem: null, partial: false };
  }

  #marked = (text: string, search: string): TextPart[] =>
    highlight(text, search.replaceAll('"', "")).map((part) => ({ text: part.text, hit: part.match }));
  #passages = (id: number) =>
    (this.documents?.get(id) ?? []).map((text, index) => ({
      id: id * 1000 + index,
      place: this.files.find((file) => file.id === id)?.recording
        ? { kind: "time" as const, number: index * 195, label: null, confidence: null, inside: null }
        : languageOf(this.files.find((file) => file.id === id)?.name ?? "", "")
          ? { kind: "lines" as const, number: this.#linesBefore(id, index) + 1, label: null, confidence: null, inside: null }
          : { kind: "page" as const, number: index + 1, label: null, confidence: null, inside: null },
      text: text.trimEnd(),
    }));
  #linesBefore = (id: number, index: number) => (this.documents?.get(id) ?? []).slice(0, index).join("\n").split("\n").length - (index === 0 ? 1 : 0);
  searchContents = async (query: SearchQuery) => {
    const words = query.text.toLowerCase().replaceAll('"', "").split(/\s+/).filter(Boolean);
    const files = (await this.searchFiles({ ...query, text: "", limit: Infinity })).items;
    const items: ContentHit[] = files.flatMap((file) =>
      this.#passages(file.id)
        .filter(({ text }) => words.length > 0 && words.every((word) => text.toLowerCase().includes(word)))
        .map(({ id, place, text }) => ({ id, place, file, snippet: this.#marked(text, query.text) })),
    );
    return { items, nextCursor: null };
  };
  scans = true;
  getTextSummary = async () => this.documents && { read: this.documents.size, partial: 0, problems: 0, scans: this.scans };
  readText: Core["readText"] = async (fileId, text, at, backwards) => {
    const all = this.#passages(fileId);
    const start = at === undefined ? 0 : all.findIndex((each) => each.id >= at);
    // Two pages at a time, so that tests see both directions.
    const [from, to] = backwards ? [Math.max(0, start - 2), start] : [start, start + 2];
    return {
      items: all.slice(from, to).map((each) => ({ ...each, text: this.#marked(each.text, text) })),
      hasEarlier: from > 0,
      hasLater: to < all.length,
    };
  };
  /** What a ZIP file holds, by folder. A problem stands for the whole file. */
  archives = new Map<string, ArchiveRow[]>([
    [
      "",
      [
        archiveRow("Harbour walk", { folder: true, size: 412_000_000, files: 3 }),
        archiveRow("older.zip", { size: 88_000_000, note: "nested" }),
        archiveRow("notes.txt", { size: 2048 }),
      ],
    ],
    ["Harbour walk", [archiveRow("IMG_0412.jpg", { size: 4_100_000 }), archiveRow("..\u{fffd}", { note: "unsafe_name" })]],
  ]);
  archiveProblem: string | null = null;
  listArchive = async (_: number, folder: string): Promise<ArchivePage> => ({
    problem: this.archiveProblem,
    items: this.archiveProblem ? [] : (this.archives.get(folder) ?? []),
    nextCursor: null,
    files: 5,
    size: 500_000_000,
    nested: true,
    complete: true,
  });
  /** Null stands for a version without AI. */
  ai: AiStatus | null = null;
  /** As if this version came with AI. The names say which models were added. */
  giveAi(...added: string[]): void {
    const model = (name: string, purpose: "answers" | "search", size: number, maker: string, file: string) => ({
      id: name,
      name,
      purpose,
      size,
      maker,
      file,
      licence: "Apache-2.0",
      here: added.includes(name),
      broken: false,
      site: "Hugging Face",
      partial: 0,
    });
    this.ai = {
      folder: "C:\\Users\\Asha\\AppData\\Local\\Neofile\\ai-models\\models",
      models: [
        model("Gemma 4 E2B", "answers", 2_620_370_976, "Google, packed by Unsloth", "gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf"),
        model("Qwen3.5 4B", "answers", 2_740_937_888, "Alibaba, packed by Unsloth", "Qwen3.5-4B-Q4_K_M.gguf"),
        model("nomic-embed-text-v2-moe", "search", 512_225_120, "Nomic AI", "nomic-embed-text-v2-moe.Q8_0.gguf"),
      ],
      adding: [],
      problems: [],
    };
  }
  /** What one question for the status adds to each of them, as a part of the whole. */
  addedShare = 0.5;
  /** The file that the next picker returns, by the name of its model. */
  pickedModel: string | null = "nomic-embed-text-v2-moe";
  getAiStatus = async () => {
    for (const adding of this.ai?.adding ?? []) {
      adding.done += adding.total * this.addedShare;
      if (this.ai && adding.done > adding.total) {
        for (const model of this.ai.models) if (model.id === adding.id) model.here = true;
        this.ai.adding = this.ai.adding.filter((each) => each !== adding);
        // oxlint-disable-next-line no-await-in-loop -- there is only one search model
        if (this.settings["search.meaning"] === "on") await this.prepareMeaning();
      }
    }
    return structuredClone(this.ai);
  };
  chooseModel = async (): Promise<ChosenModel | null> => {
    const model = this.ai?.models.find((each) => each.name === this.pickedModel);
    if (!model) return null;
    const { name, purpose, size, licence } = model;
    return { id: 1, name, purpose, size, licence, folder: "C:\\Users\\Asha\\AppData\\Local\\Neofile\\ai-models", free: 250e9, enoughSpace: true };
  };
  addModel = async () => {
    const model = this.ai?.models.find((each) => each.name === this.pickedModel);
    if (model) this.#adding(model, "copying", 0);
  };
  downloadModel = async (modelId: string) => {
    const model = this.ai?.models.find((each) => each.id === modelId);
    if (model) this.#adding(model, "downloading", model.partial);
  };
  #adding({ id, name, file, size }: AiModel, stage: "copying" | "downloading", done: number) {
    this.ai?.adding.push({ id, name, file, stage, done, total: size });
  }
  discardDownload = async (modelId: string) => {
    for (const model of this.ai?.models ?? []) if (model.id === modelId) model.partial = 0;
  };
  cancelAddingModel = async (modelId: string) => {
    if (!this.ai) return;
    const adding = this.ai.adding.find(({ id }) => id === modelId);
    // A stopped download keeps what arrived.
    for (const model of this.ai.models) if (adding?.stage === "downloading" && model.id === modelId) model.partial = adding.done;
    this.ai.adding = this.ai.adding.filter((each) => each !== adding);
  };
  removeModel = async (modelId: string) => {
    for (const model of this.ai?.models ?? []) if (model.id === modelId) model.here = false;
  };
  /** Documents that can be found by meaning. */
  prepared = 0;
  getMeaningSummary = async () => {
    if (!this.ai) return null;
    const on = this.settings["search.meaning"] === "on";
    const model = this.ai.models.some((each) => each.purpose === "search" && each.here);
    return { on, model, documents: this.documents?.size ?? 0, ready: on ? this.prepared : 0 };
  };
  prepareMeaning = async () => {
    const job = { ...(await this.readDocuments()), kind: "meaning" as const };
    this.jobs[0] = job;
    return { ...job };
  };
  /** What a search by meaning finds: words that stand for other words. */
  meanings = new Map<string, string>();
  searchMeaning = async (query: SearchQuery) => {
    const page = await this.searchContents({ ...query, text: this.meanings.get(query.text) ?? "" });
    for (const hit of page.items) hit.snippet = [{ text: hit.snippet.map(({ text }) => text).join(""), hit: false }];
    return page;
  };
  /** What becomes of the next question. */
  reply: Partial<Question> = {};
  question: Question | null = null;
  looks = 0;
  /** What the model makes of a task. Without it, the work fails. */
  outcome: ((task: AiTask) => AiOutcome) | null = null;
  tasks: AiTask[] = [];
  aiWork: AiWork | null = null;
  startAiWork = async (task: AiTask) => {
    this.tasks.push(task);
    this.#ids += 1;
    this.aiWork = { id: this.#ids, state: "starting", model: "Gemma 4 E2B", done: 0, total: 2, problem: null, result: null };
    return { ...this.aiWork };
  };
  getAiWork = async () => {
    const work = this.aiWork;
    if (work?.state === "starting") this.aiWork = { ...work, state: "working", done: 1 };
    else if (work?.state === "working") {
      const result = this.outcome?.(this.tasks.at(-1)!) ?? null;
      this.aiWork = { ...work, state: result ? "done" : "failed", result, problem: result ? null : "The model took too long." };
    }
    return this.aiWork && { ...this.aiWork };
  };
  dropAiWork = async () => {
    this.aiWork = null;
  };
  renameSuggestedFolder = async (_workId: number, folder: number, name: string) => {
    const result = this.aiWork?.result;
    if (!this.aiWork || result?.kind !== "folders") throw fail("NOT_FOUND", "Ask for the suggestion again.");
    if (/[/\\]/.test(name)) throw fail("INVALID_INPUT", "A folder cannot have this name.");
    const old = result.folders[folder]!.path;
    const plan = this.makePlan(result.plan.folder, result.plan.items.map((item) => (item.newFolder === old ? { ...item, newFolder: name } : item)));
    const folders = result.folders.map((each) => (each.number === folder ? { ...each, name, path: name } : each));
    this.aiWork = { ...this.aiWork, result: { ...result, plan, folders } };
    return this.aiWork;
  };
  /** A plan that can be approved. */
  makePlan(folder: string, items: PlanItem[]): MovePlan {
    this.#ids += 1;
    this.#plan = { id: this.#ids, folder, by: "suggested", items, more: false };
    return this.#plan;
  }
  planRename = async (fileId: number, name: string) => {
    const file = this.#file(fileId);
    const item = { number: 0, name: file.name, folder: "", newFolder: "", newName: name, renamed: this.taken.has(name), problem: null };
    return this.makePlan(file.displayFolder, [item]);
  };
  askedIn: number | null = null;
  askedAbout: number | null = null;
  askQuestion = async (question: string, rootId: number | null = null, fileId: number | null = null, plain = false) => {
    this.askedIn = rootId;
    this.askedAbout = fileId;
    const said = question.trim();
    const open = fileId !== null && /^open it/i.test(said);
    const act = plain ? null : open ? "open" : /^(can you |please )*(move|rename) /i.test(said) ? "change" : null;
    this.looks = 0;
    this.question = {
      id: (this.question?.id ?? 0) + 1,
      question: question.trim(),
      state: "searching",
      model: "Gemma 4 E2B",
      about: false,
      act,
      statements: [],
      sources: [],
      why: null,
      closest: [],
      files: [],
      problem: null,
    };
    if (act) this.question.state = "answered";
    return { ...this.question };
  };
  getQuestion = async () => {
    this.looks += 1;
    if (this.question?.state === "searching" && this.looks > 1) this.question = { ...this.question, state: "answering" };
    else if (this.question?.state === "answering") this.question = { ...this.question, ...this.reply };
    return this.question && { ...this.question };
  };
  dropQuestion = async () => {
    this.question = null;
  };
  readDocuments = async () => {
    this.#ids += 1;
    const job: ScanJob = {
      id: this.#ids,
      kind: "texts",
      rootId: 0,
      state: this.#isBusy() ? "queued" : "running",
      filesSeen: 0,
      filesTotal: this.documents?.size ?? 0,
      held: null,
      automatic: false,
      bytesSeen: 0,
      errors: 0,
      startedMs: this.#now,
      finishedMs: null,
      currentFolder: null,
    };
    this.jobs.unshift(job);
    return { ...job };
  };

  #begin(root: Root): ScanJob {
    const queued = this.#isBusy();
    this.#ids += 1;
    const job: ScanJob = {
      id: this.#ids,
      kind: "scan",
      rootId: root.id,
      state: queued ? "queued" : "running",
      filesSeen: 0,
      filesTotal: null,
      held: null,
      automatic: false,
      bytesSeen: 0,
      errors: 0,
      startedMs: this.#now,
      finishedMs: null,
      currentFolder: "",
    };
    this.jobs.unshift(job);
    if (!queued) root.status = "scanning";
    return job;
  }

  #finish(job: ScanJob): void {
    if (job.kind === "copies") {
      this.checkedMs = this.#now;
      this.notCompared = false;
      Object.assign(job, { state: "completed", filesSeen: job.filesTotal, filesTotal: null, finishedMs: this.#now });
      return;
    }
    if (job.kind === "meaning") this.prepared = this.documents?.size ?? 0;
    if (job.kind === "texts" || job.kind === "meaning") {
      Object.assign(job, { state: "completed", filesSeen: job.filesTotal, filesTotal: null, finishedMs: this.#now });
      return;
    }
    this.notCompared = true;
    const root = this.#root(job.rootId);
    this.#read(job, this.#filesPerRoot);
    const isFirst = this.roots[0] === root;
    const errors = isFirst ? [] : SKIPPED.map(([path, reason], id) => ({ id, path, reason }));
    this.errors.set(job.id, errors);
    Object.assign(job, {
      state: "completed",
      errors: errors.length,
      finishedMs: this.#now,
      currentFolder: null,
    });
    Object.assign(root, { status: "ready", lastScanMs: this.#now });
  }

  /** Adds files until the scan has seen `count` of them. */
  #read(job: ScanJob, count: number): void {
    const root = this.#root(job.rootId);
    for (; job.filesSeen < count; job.filesSeen += 1) {
      const index = job.filesSeen;
      if (index < root.files) continue;
      const base = NAMES[index % NAMES.length] ?? "file";
      const round = Math.floor(index / NAMES.length);
      const dot = base.lastIndexOf(".");
      const [stem, extension] = dot > 0 ? [base.slice(0, dot), base.slice(dot + 1)] : [base, ""];
      const inside = FOLDERS[index % FOLDERS.length] ?? "";
      const modifiedMs = this.#now - index * 9 * 3_600_000;
      this.#ids += 1;
      this.files.push({
        id: this.#ids,
        name: `${stem}${round ? `-${round}` : ""}${extension && `.${extension}`}`,
        displayFolder: inside ? `${root.displayPath}\\${inside.replaceAll("/", "\\")}` : root.displayPath,
        extension,
        size: ((index * 7919) % 5000) ** 2,
        modifiedMs,
        createdMs: modifiedMs - 60_000,
        missing: root.status === "unavailable",
        cloudOnly: false,
        openable: extension !== "exe",
        copies: 0,
        text: null,
        archive: extension === "zip" || extension === "rar",
        tables: extension === "xlsx" || extension === "docx",
        recording: extension === "m4a" || extension === "mp4",
        groups: [],
        bookmarked: false,
        note: null,
      });
      root.files += 1;
    }
    job.currentFolder = FOLDERS[job.filesSeen % FOLDERS.length] ?? "";
  }

  #root(id: number): Root {
    const root = this.roots.find((each) => each.id === id);
    if (!root) throw fail("NOT_FOUND", "That folder is not in Neofile.");
    return root;
  }

  #job(id: number): ScanJob {
    const job = this.jobs.find((each) => each.id === id);
    if (!job) throw fail("NOT_FOUND", "That scan is no longer listed.");
    return job;
  }

  /** Marks a folder as unreachable, as a disconnected drive would be. */
  disconnect(path: string): void {
    const root = this.roots.find((each) => each.displayPath === path);
    if (root) root.status = "unavailable";
    for (const file of this.files) if (file.displayFolder.startsWith(path)) file.missing = true;
  }

  addRoots = async () => {
    const picked = this.picks.shift();
    if (!picked) return null;
    const result: AddedRoots = { added: [], refused: [] };
    for (const path of [picked].flat()) {
      if (this.roots.some((root) => root.displayPath === path)) {
        result.refused.push({ name: path.split("\\").at(-1) ?? path, message: `That folder is already covered by ${path}.` });
      } else result.added.push({ ...this.#add(path) });
    }
    return result;
  };
  listRoots = async () => this.roots.map((root) => ({ ...root }));
  removeRoot = async (rootId: number) => {
    const { displayPath } = this.#root(rootId);
    if (this.jobs.some((job) => job.rootId === rootId && job.finishedMs === null)) {
      throw fail("ALREADY_RUNNING", "This folder is being scanned. Cancel the scan first.");
    }
    this.roots = this.roots.filter((root) => root.id !== rootId);
    this.jobs = this.jobs.filter((job) => job.rootId !== rootId);
    this.files = this.files.filter((file) => !file.displayFolder.startsWith(displayPath));
  };
  listExclusions = async () => [...this.exclusions];
  addExclusion: Core["addExclusion"] = async (rootId, kind, pattern) => {
    if (/[/\\*?]/.test(pattern)) throw fail("INVALID_INPUT", "Enter a plain name, without a path or wildcards.");
    this.#ids += 1;
    const rule = { id: this.#ids, rootId, kind, pattern };
    this.exclusions.push(rule);
    return rule;
  };
  removeExclusion = async (id: number) => {
    this.exclusions = this.exclusions.filter((rule) => rule.id !== id);
  };
  startScan = async (rootId: number) => {
    const root = this.#root(rootId);
    const known = this.jobs.find((job) => job.rootId === rootId && job.finishedMs === null);
    return { ...(known ?? this.#begin(root)) };
  };
  pauseScan = async (id: number) => this.#ask(id, "paused");
  resumeScan = async (id: number) => this.#ask(id, "running");
  cancelScan = async (id: number) => this.#ask(id, "cancelled");
  #ask(id: number, state: "paused" | "running" | "cancelled"): ScanJob {
    const job = this.#job(id);
    if (job.state === "queued") {
      if (state === "cancelled") Object.assign(job, { state, finishedMs: this.#now });
    } else if (job.finishedMs === null) {
      // As in the real core, a cancelled scan counts as running until the next look at the list.
      if (state === "cancelled") this.#cancelled = id;
      else if (this.#cancelled !== id) job.state = state;
    }
    return { ...job };
  }
  /** Each look at the list moves a running scan on, so tests decide how fast it goes. */
  listScanJobs = async (cursor?: string) => {
    const stopped = this.jobs.find((each) => each.id === this.#cancelled && each.finishedMs === null);
    if (stopped) {
      Object.assign(stopped, { state: "cancelled", finishedMs: this.#now, currentFolder: null });
      if (stopped.kind === "scan") this.#root(stopped.rootId).status = "ready";
    }
    const next = this.jobs.findLast((each) => each.state === "queued");
    if (next && !this.jobs.some((each) => each.state === "running" || each.state === "paused")) {
      next.state = "running";
      if (next.kind === "scan") this.#root(next.rootId).status = "scanning";
    }
    const job = this.jobs.find((each) => each.state === "running");
    if (job) {
      const seen = job.filesSeen + this.#speed;
      if (seen >= (job.filesTotal ?? this.#filesPerRoot)) this.#finish(job);
      else if (job.kind !== "scan") job.filesSeen = seen;
      else this.#read(job, seen);
    }
    const start = Number(cursor ?? 0);
    const items = this.jobs.slice(start, start + PAGE).map((each) => ({ ...each }));
    return { items, nextCursor: this.jobs.length > start + PAGE ? String(start + PAGE) : null };
  };
  listScanErrors = async (jobId: number) => ({ items: this.errors.get(jobId) ?? [], nextCursor: null });

  searchFiles: Core["searchFiles"] = async (query: SearchQuery) => {
    const words = query.text.toLowerCase().split(/\s+/).filter(Boolean);
    const folder = query.rootId === undefined ? "" : this.#root(query.rootId).displayPath;
    const found = this.files.filter(
      (file) =>
        words.every((word) => `${file.name}\n${file.displayFolder}`.toLowerCase().includes(word)) &&
        (!query.extensions || query.extensions.includes(file.extension)) &&
        within(file.size, query.minSize, query.maxSize) &&
        within(file.modifiedMs ?? 0, query.modifiedAfterMs, query.modifiedBeforeMs) &&
        file.displayFolder.startsWith(folder),
    );
    if (query.matchCase) keepOnly(found, (file) => query.text.split(/\s+/).every((word) => file.name.includes(word)));
    const order = {
      relevance: () => 0,
      name: (a: FileDetails, b: FileDetails) => (a.name < b.name ? -1 : 1),
      size: (a: FileDetails, b: FileDetails) => a.size - b.size,
      modified: (a: FileDetails, b: FileDetails) => (a.modifiedMs ?? 0) - (b.modifiedMs ?? 0),
    }[query.sort];
    found.sort(order);
    if (query.descending) found.reverse();
    const group = { none: () => "", type: (file: FileDetails) => file.extension, folder: (file: FileDetails) => file.displayFolder, date: (file: FileDetails) => String(99999 - Math.floor((file.modifiedMs ?? 0) / 86_400_000)).padStart(6, "0") }[query.group ?? "none"];
    found.sort((a, b) => (group(a) < group(b) ? -1 : group(a) > group(b) ? 1 : 0));
    const start = Number(query.cursor ?? 0);
    const end = start + (query.limit ?? PAGE);
    return { items: found.slice(start, end), nextCursor: found.length > end ? String(end) : null };
  };
  /** What a search that finds nothing offers instead. */
  close: SampleCore["files"] = [];
  closeNames = async () => this.close;
  countFiles = async (query: SearchQuery) => (await this.searchFiles({ ...query, limit: Infinity })).items.length;
  saved: SavedSearch[] = [];
  listSavedSearches = async () => this.saved.map((each) => ({ ...each })).toSorted((a, b) => (a.name < b.name ? -1 : 1));
  saveSearch = async (name: string, search: SavedChoices) => {
    this.#taken(name);
    this.#ids += 1;
    this.saved.push({ id: this.#ids, name, search, folderGone: false });
    return this.#ids;
  };
  renameSavedSearch = async (id: number, name: string) => {
    this.#taken(name);
    const saved = this.saved.find((each) => each.id === id);
    if (saved) saved.name = name;
  };
  deleteSavedSearch = async (id: number) => {
    this.saved = this.saved.filter((each) => each.id !== id);
  };
  #taken(name: string): void {
    if (this.saved.some((each) => each.name.toLowerCase() === name.toLowerCase())) {
      throw fail("INVALID_INPUT", "A saved search has this name already.");
    }
  }
  /** Files are in groups by ID, with the group's own list as the only record. */
  groups: (Omit<FileGroup, "files"> & { members: number[] })[] = [];
  #fixedGroups = () =>
    [
      { id: -1, kind: "bookmarks" as const, name: "Bookmarks", files: this.files.filter((file) => file.bookmarked) },
      { id: -2, kind: "notes" as const, name: "Notes", files: this.files.filter((file) => file.note) },
    ].filter(({ files }) => files.length > 0);
  listGroups = async (): Promise<FileGroup[]> => [
    ...this.#fixedGroups().map((group) => ({ ...group, files: group.files.length })),
    ...this.groups
      .map(({ members, ...group }) => ({ ...group, files: members.length }))
      .toSorted((a, b) => (`${a.kind} ${a.name}` < `${b.kind} ${b.name}` ? -1 : 1)),
  ];
  listGroupFiles = async (groupId: number) => {
    const fixed = this.#fixedGroups().find(({ id }) => id === groupId)?.files.map(({ id }) => id);
    const members = fixed ?? this.groups.find(({ id }) => id === groupId)?.members ?? [];
    return {
      items: members.map((id) => ({ file: this.#file(id), addedMs: this.#now, note: this.#file(id).note })),
      nextCursor: null,
    };
  };
  addGroup = async (kind: GroupKind, name: string) => {
    if (this.groups.some((each) => each.kind === kind && each.name.toLowerCase() === name.toLowerCase())) {
      throw fail("INVALID_INPUT", `There is a ${kind} with this name already.`);
    }
    this.#ids += 1;
    this.groups.push({ id: this.#ids, kind, name, members: [] });
    return this.#ids;
  };
  renameGroup = async (groupId: number, name: string) => {
    const group = this.groups.find(({ id }) => id === groupId);
    if (group) group.name = name;
  };
  deleteGroup = async (groupId: number) => {
    this.groups = this.groups.filter(({ id }) => id !== groupId);
  };
  setBookmark = async (fileId: number, on: boolean) => {
    this.#file(fileId).bookmarked = on;
  };
  setFileGroups = async (fileId: number, groupIds: number[], newTags: string[], note: string) => {
    this.#file(fileId).note = note.trim() || null;
    const wanted = [...groupIds];
    for (const name of newTags) wanted.push(await this.addGroup("tag", name));
    for (const group of this.groups) {
      const others = group.members.filter((id) => id !== fileId);
      group.members = wanted.includes(group.id) ? [...others, fileId] : others;
    }
  };
  takeOutOfGroup = async (groupId: number, fileId: number) => {
    if (groupId === -1) return this.setBookmark(fileId, false);
    const group = this.groups.find(({ id }) => id === groupId);
    if (group) group.members = group.members.filter((id) => id !== fileId);
  };
  #file(id: number): FileDetails {
    const file = this.files.find((each) => each.id === id);
    if (!file) throw fail("NOT_FOUND", "That file is no longer in the index.");
    return file;
  }
  getFile = async (id: number) => {
    const file = this.#file(id);
    const groups = (await this.listGroups()).filter(({ id: group }) =>
      this.groups.some((each) => each.id === group && each.members.includes(id)),
    );
    return { ...file, groups, copies: this.checkedMs === null ? 0 : this.#same(file).length - 1 };
  };
  /** Here, files with the same name and size count as copies. */
  #same(file: FileDetails): FileDetails[] {
    return this.files.filter((each) => each.name === file.name && each.size === file.size && !each.missing);
  }
  #groups(): DuplicateGroup[] {
    if (this.checkedMs === null) return [];
    return this.files
      .filter((file) => file.size > 0 && this.#same(file)[0] === file && this.#same(file).length > 1)
      .map((file) => ({
        fileId: file.id,
        name: file.name,
        extension: file.extension,
        size: file.size,
        copies: this.#same(file).length,
        extraBytes: file.size * (this.#same(file).length - 1),
      }))
      .toSorted((a, b) => b.extraBytes - a.extraBytes);
  }
  findDuplicates = async () => {
    const known = this.jobs.find((job) => job.kind === "copies" && job.finishedMs === null);
    if (known) return { ...known };
    this.#ids += 1;
    const job: ScanJob = {
      id: this.#ids,
      kind: "copies",
      rootId: 0,
      state: this.#isBusy() ? "queued" : "running",
      filesSeen: 0,
      filesTotal: this.files.length,
      held: null,
      automatic: false,
      bytesSeen: 0,
      errors: 0,
      startedMs: this.#now,
      finishedMs: null,
      currentFolder: null,
    };
    this.jobs.unshift(job);
    return { ...job };
  };
  getDuplicateSummary = async () => {
    const groups = this.#groups();
    return {
      checkedMs: this.checkedMs,
      outdated: this.notCompared,
      groups: groups.length,
      extraBytes: groups.reduce((total, group) => total + group.extraBytes, 0),
      notConnected: this.roots.filter((root) => root.status === "unavailable").length,
    };
  };
  listDuplicateGroups = async (cursor?: string) => {
    const start = Number(cursor ?? 0);
    const groups = this.#groups();
    const nextCursor = groups.length > start + PAGE ? String(start + PAGE) : null;
    return { items: groups.slice(start, start + PAGE), nextCursor };
  };
  listCopies = async (fileId: number) => ({
    items: this.#same(this.#file(fileId)).map(({ id, name, displayFolder, modifiedMs }) => ({
      id,
      name,
      displayFolder,
      modifiedMs,
      sameFile: false,
    })),
    nextCursor: null,
  });
  /** Whether this version can move files. */
  organise = false;
  changes: Change[] = [];
  /** Names that are taken in the folder they would go to. */
  taken = new Set<string>();
  #plan: MovePlan | null = null;
  #moved = new Map<number, ChangeItem[]>();
  listLooseFolders = async () =>
    this.organise
      ? this.roots.map((root) => ({
          id: root.id,
          displayPath: root.displayPath,
          files: this.files.filter((file) => file.displayFolder === root.displayPath).length,
        }))
      : null;
  planMoves = async (folderId: number, by: SortBy): Promise<MovePlan> => {
    const folder = this.#root(folderId);
    const items = this.files
      .filter((file) => file.displayFolder === folder.displayPath)
      .map((file, number) => {
        const renamed = this.taken.has(file.name);
        return {
          number,
          name: file.name,
          folder: "",
          newFolder: by === "month" ? "2025-02" : file.extension === "jpg" ? "Pictures" : "Documents",
          newName: renamed ? file.name.replace(/(\.\w+)$/, " (2)$1") : file.name,
          renamed,
          problem: file.cloudOnly ? "cloud_only" : null,
        };
      });
    this.#ids += 1;
    const plan: MovePlan = { id: this.#ids, folder: folder.displayPath, by, items, more: false };
    this.#plan = plan;
    return plan;
  };
  approveMoves = async (planId: number, numbers: number[]) => {
    const plan = this.#plan;
    if (plan?.id !== planId) throw fail("NOT_FOUND", "Make the plan again.");
    const items = plan.items
      .filter((item) => numbers.includes(item.number))
      .map((item) => ({
        id: item.number + 1,
        from: item.name,
        to: `${item.newFolder}/${item.newName}`,
        state: "moved" as const,
        reason: null,
      }));
    this.#ids += 1;
    this.#moved.set(this.#ids, items);
    this.changes.unshift({
      id: this.#ids,
      by: plan.by,
      folder: plan.folder,
      createdMs: this.#now,
      state: "ended",
      moved: items.length,
      kept: 0,
      returned: 0,
    });
    return this.#didMove(plan.folder, items.length);
  };
  undoChange = async (changeId: number) => {
    const change = this.changes.find((each) => each.id === changeId);
    if (!change) throw fail("NOT_FOUND", "There is nothing to undo.");
    const files = change.moved;
    Object.assign(change, { returned: files, moved: 0 });
    this.#moved.set(changeId, (this.#moved.get(changeId) ?? []).map((item) => ({ ...item, state: "returned" })));
    return this.#didMove(change.folder, files);
  };
  listChanges = async (cursor?: string) => {
    const older = this.changes.filter((change) => !cursor || change.id < Number(cursor));
    const items = older.slice(0, this.changesPage).map((change) => ({ ...change }));
    return { items, nextCursor: older.length > items.length ? String(items.at(-1)?.id) : null };
  };
  listChangeItems = async (changeId: number) => ({ items: this.#moved.get(changeId) ?? [], nextCursor: null });
  #didMove(folder: string, files: number): ScanJob {
    this.#ids += 1;
    const job: ScanJob = {
      id: this.#ids,
      kind: "moves",
      rootId: this.roots.find((root) => root.displayPath === folder)?.id ?? 0,
      state: "completed",
      filesSeen: files,
      filesTotal: null,
      held: null,
      automatic: false,
      bytesSeen: 0,
      errors: 0,
      startedMs: this.#now,
      finishedMs: this.#now,
      currentFolder: null,
    };
    this.jobs.unshift(job);
    return { ...job };
  }
  getUnexpectedType = async (fileId: number) => this.unexpected.get(this.#file(fileId).name) ?? null;
  getFileDates = async () => {
    const midnight = (years: number, days: number) => {
      const now = new Date(this.#now);
      return new Date(now.getFullYear() - years, now.getMonth(), now.getDate() + days).getTime();
    };
    const between = (from: number, to: number) =>
      this.files.filter(({ modifiedMs }) => modifiedMs !== null && modifiedMs >= from && modifiedMs < to).length;
    const first = midnight(0, -29);
    const ages = {
      pastDays: between(first, midnight(0, 1)),
      pastYear: between(midnight(1, 0), first),
      oneToTwoYears: between(midnight(2, 0), midnight(1, 0)),
      twoToFiveYears: between(midnight(5, 0), midnight(2, 0)),
      older: between(-Infinity, midnight(5, 0)),
    };
    return {
      days: Array.from({ length: 30 }, (_, at) => ({ startMs: midnight(0, at - 29), files: between(midnight(0, at - 29), midnight(0, at - 28)) })),
      ages: { ...ages, notKnown: this.files.length - Object.values(ages).reduce((all, count) => all + count, 0) },
    };
  };
  getStorageSummary = async () => {
    const by = (key: (file: FileDetails) => string) =>
      [...new Set(this.files.map(key))]
        .map((name) => ({ name, ...sum(this.files.filter((file) => key(file) === name)) }))
        .toSorted((a, b) => b.bytes - a.bytes);
    const top = ({ displayFolder }: FileDetails) => {
      const root = this.roots.find((each) => displayFolder.startsWith(each.displayPath))?.displayPath ?? "";
      const inside = displayFolder.slice(root.length + 1).split("\\")[0];
      return inside ? `${root}\\${inside}` : root;
    };
    return {
      ...sum(this.files),
      cloudBytes: 0,
      byExtension: by((file) => file.extension).map(({ name, ...use }) => ({ extension: name, ...use })),
      byFolder: by(top).map(({ name, ...use }) => ({
        displayPath: name,
        loose: this.roots.some((root) => root.displayPath === name),
        ...use,
      })),
      byDrive: by((file) => file.displayFolder.slice(0, 2)).map((use) => ({
        ...use,
        capacity: 512 * 1024 ** 3,
        connected: this.files.some((file) => file.displayFolder.startsWith(use.name) && !file.missing),
      })),
      byRoot: this.roots.map((root) => ({
        rootId: root.id,
        bytes: sum(this.files.filter((file) => file.displayFolder.startsWith(root.displayPath))).bytes,
      })),
    };
  };
  rebuildIndex = async () => {
    this.files = [];
    this.jobs = [];
    this.checkedMs = null;
    for (const root of this.roots) Object.assign(root, { status: "ready", lastScanMs: null, files: 0 });
    return { folders: this.roots.length, foldersKept: true, settingsKept: true, libraryKept: true, ...this.rebuilt };
  };
  openFile = async (id: number) => {
    const file = this.#file(id);
    if (!file.openable) throw fail("NOT_OPENABLE", "Programs and scripts can’t be opened from Neofile.");
    this.asked.push(`open ${file.name}`);
    this.opened.push(id);
  };
  shared: string[] = [];
  canShare = async () => true;
  shareText = async (text: string) => {
    this.shared.push(text);
  };
  revealFile = async (id: number) => {
    this.asked.push(`reveal ${this.#file(id).name}`);
  };
  /** Pairs of similar files by name, with the wording they have in common. */
  similar: [string, string, number][] = [];
  #named = (name: string) => {
    const file = this.files.find((each) => each.name === name);
    if (!file) throw fail("NOT_FOUND", name);
    return file;
  };
  listSimilar = async () => ({
    items: this.similar.map(([first, other, percent]) => ({
      file: this.#named(first),
      others: [{ file: this.#named(other), percent, sameText: percent === 100, sameName: false }],
      more: 0,
    })),
    nextCursor: null,
  });
  /** Page by page: the first page is the same, and every other one is a change. */
  compareFiles: Core["compareFiles"] = async (fileId, otherId) => {
    const [left, right] = [this.#passages(fileId), this.#passages(otherId)];
    const side = (passage: (typeof left)[number] | undefined, hit: boolean) =>
      passage ? { passageId: passage.id, place: passage.place, text: [{ text: passage.text, hit }] } : null;
    const rows = Array.from({ length: Math.max(left.length, right.length) }, (_, at) => ({
      change: at === 0 ? null : at,
      left: side(left[at], at > 0),
      right: side(right[at], at > 0),
      skipped: 0,
    }));
    return {
      left: this.#file(fileId),
      right: this.#file(otherId),
      changes: rows.length - 1,
      rows: [{ change: null, left: null, right: null, skipped: 12 }, ...rows],
      cut: false,
      partial: false,
      unread: !this.documents?.has(fileId) || !this.documents?.has(otherId),
    };
  };
  emptyFolders = ["Temp\\export", "New folder"].map((path, id) => ({ id, displayPath: `D:\\Documents\\${path}` }));
  /** One at a time, so that tests see the next page. */
  listEmptyFolders = async (cursor?: string) => {
    const at = Number(cursor ?? 0);
    return {
      items: this.emptyFolders.slice(at, at + 1),
      nextCursor: this.emptyFolders.length > at + 1 ? String(at + 1) : null,
    };
  };
  revealFolder = async (id: number) => {
    this.asked.push(`reveal ${this.emptyFolders.find((each) => each.id === id)?.displayPath}`);
  };
  getSettings = async () => {
    if (this.appLocked) throw fail("LOCKED", "Neofile is locked.");
    return { ...this.settings };
  };
  /** What is kept of the questions, as the file beside the index holds it. */
  talks: readonly KeptTalk[] = [];
  getTalks = async () => this.talks;
  saveTalks = async (talks: readonly KeptTalk[]) => {
    this.talks = talks;
  };
  setSetting = async (key: string, value: string) => {
    if (!(key in this.settings)) throw fail("INVALID_INPUT", "There is no setting with that name.");
    this.settings[key] = value;
    if (key === "search.contents" && value === "off") this.documents?.clear();
    return { ...this.settings };
  };
  /** The file that the next import finds. Null is a cancelled dialog. */
  importFile: { settings: Record<string, string>; rules?: ImportPreview["rules"] } | null = null;
  /** Every export, with whether it held skip rules. */
  exported: boolean[] = [];
  exportSettings = async (withRules: boolean) => {
    this.exported.push(withRules);
    return true;
  };
  chooseImport = async (): Promise<ImportPreview | null> => {
    if (!this.importFile) return null;
    const changes = Object.entries(this.importFile.settings)
      .filter(([key, to]) => this.settings[key] !== to)
      .map(([key, to]) => ({
        key,
        from: this.settings[key] ?? "",
        to,
        weaker:
          to === (key === "notify.showNames" ? "on" : "off") &&
          ["scan.skipSystem", "scan.skipHidden", "privacy.redactLogs", "notify.showNames"].includes(key),
      }));
    return { id: 1, changes, rules: this.importFile.rules ?? [] };
  };
  applyImport = async (_id: number, allowWeaker: boolean) => {
    const preview = await this.chooseImport();
    for (const { key, to, weaker } of preview?.changes ?? []) if (allowWeaker || !weaker) this.settings[key] = to;
    return { ...this.settings };
  };
  backups: { atMs: number; settings: Record<string, string> }[] = [];
  listSettingsBackups = async () => this.backups.map(({ atMs }) => ({ atMs }));
  backUpSettings = async () => {
    const [last] = this.backups;
    if (last && JSON.stringify(last.settings) === JSON.stringify(this.settings)) return false;
    this.backups.unshift({ atMs: Date.now() + this.backups.length, settings: { ...this.settings } });
    return true;
  };
  readSettingsBackup = async (atMs: number) => this.#offer(this.backups.find((each) => each.atMs === atMs)?.settings ?? {});
  getSettingsText = async () => JSON.stringify({ settings: this.settings }, null, 2);
  readSettingsText = async (text: string) => {
    try {
      return await this.#offer((JSON.parse(text) as { settings: Record<string, string> }).settings);
    } catch {
      throw fail("INVALID_INPUT", "This text does not hold settings.");
    }
  };
  async #offer(settings: Record<string, string>): Promise<ImportPreview> {
    this.importFile = { settings };
    return (await this.chooseImport())!;
  }
  /** The bytes of a picture, by file. */
  pictures = new Map<number, Uint8Array<ArrayBuffer>>();
  picturesAsked: [fileId: number, side: number][] = [];
  getSmallPicture = async (fileId: number, side: number) => {
    this.picturesAsked.push([fileId, side]);
    return this.pictures.get(fileId)?.buffer ?? new ArrayBuffer(0);
  };
  resetSettings = async () => {
    this.settings = allSettings({ "general.welcomeDone": this.settings["general.welcomeDone"] ?? "off" });
    return { ...this.settings };
  };
  getPrivacyStatus = async () => ({
    indexPath: "C:\\Users\\Asha\\AppData\\Local\\Neofile\\index.db",
    indexBytes: 63_963_136,
    logPath: "C:\\Users\\Asha\\AppData\\Local\\Neofile\\logs\\neofile.log",
    encrypted: false,
    networkFeatures: [],
  });
  /** Boxes in columns beside each other, which is enough to see that they are used. */
  getSpaceMap = async (level: SpaceLevel, skip = 0): Promise<SpaceMap> => {
    const old = this.#now - 365 * 86_400_000;
    const root = level.kind === "folder" ? this.#root(level.value).displayPath : "";
    const files = this.files.filter(
      (file) => file.displayFolder.startsWith(root) && (level.kind !== "type" || category(file) === level.value),
    );
    const item = (target: SpaceItem["target"], label: string, of: FileDetails[]): SpaceItem => ({
      target,
      label,
      ...sum(of),
      oldBytes: sum(of.filter((file) => (file.modifiedMs ?? old) < old)).bytes,
      rect: null,
    });
    const items =
      level.kind === "types"
        ? [...new Set(files.map(category))].map((value) =>
            item({ kind: "type", value }, value.charAt(0).toUpperCase() + value.slice(1), files.filter((file) => category(file) === value)),
          )
        : level.kind === "folders"
          ? this.roots.map(({ id, displayPath }) =>
              item({ kind: "folder", value: id }, displayPath, files.filter((file) => file.displayFolder.startsWith(displayPath))),
            )
          : files.map((file) => item({ kind: "file", value: file.id }, file.name, [file]));
    items.sort((a, b) => b.bytes - a.bytes);
    items.splice(0, skip);
    const rest = items.length > 12 ? items.splice(11) : [];
    if (rest.length > 0) {
      const add = (of: (each: SpaceItem) => number) => rest.reduce((total, each) => total + of(each), 0);
      items.push({
        target: { kind: "rest" },
        label: "Everything else",
        files: add((each) => each.files),
        bytes: add((each) => each.bytes),
        oldBytes: add((each) => each.oldBytes),
        rect: null,
      });
    }
    const { bytes, files: count } = sum(files);
    // Cuts the space that is left along its longer side.
    const left = { x: 0, y: 0, width: 220, height: 100 };
    let still = bytes;
    for (const each of items) {
      if (each.bytes === 0) continue;
      const share = each.bytes / still;
      still -= each.bytes;
      if (left.width > left.height) {
        each.rect = { ...left, width: left.width * share };
        left.x += each.rect.width;
        left.width -= each.rect.width;
      } else {
        each.rect = { ...left, height: left.height * share };
        left.y += each.rect.height;
        left.height -= each.rect.height;
      }
    }
    return { files: count, bytes, items };
  };
  history: StorageHistory = { months: [], folders: [] };
  getStorageHistory = async () => structuredClone(this.history);
  deleteStorageHistory = async () => {
    this.history = { months: [], folders: [] };
  };
  suggestions: (Suggestion & { entries: SuggestionEntry[] })[] = [];
  suggest(kind: SuggestionKind, title: string, reason: string, entries: SuggestionEntry[]): void {
    const total = (of: "files" | "bytes") => entries.reduce((all, entry) => all + entry[of], 0);
    this.suggestions.push({ ...kind, title, reason, files: total("files"), bytes: total("bytes"), entries });
  }
  entry = (file: FileDetails): SuggestionEntry => ({
    id: file.id,
    name: file.name,
    displayFolder: file.displayFolder,
    files: 1,
    bytes: file.size,
    modifiedMs: file.modifiedMs,
  });
  listSuggestions = async () => this.suggestions.map((each) => ({ ...each, entries: undefined }));
  /** Two at a time, so that tests see the next page. */
  listSuggestionItems = async (kind: SuggestionKind, cursor?: string) => {
    const entries = this.suggestions.find((each) => each.kind === kind.kind)?.entries ?? [];
    const at = Number(cursor ?? 0);
    return { items: entries.slice(at, at + 2), nextCursor: entries.length > at + 2 ? String(at + 2) : null };
  };
  /** Every export of data and every report, in order. */
  exports: unknown[] = [];
  /** When set, an export runs until it is cancelled. */
  slowExport = false;
  #stopExport: (() => void) | null = null;
  exportData = async (choices: ExportChoices) => {
    this.exports.push(choices);
    if (!this.slowExport) return true;
    return new Promise<boolean>((resolve) => {
      this.#stopExport = () => resolve(false);
    });
  };
  cancelExport = async () => {
    this.exports.push("cancelled");
    this.#stopExport?.();
  };
  exportReport = async (groupId: number, files: boolean, notes: boolean, format: ReportFormat) => {
    this.exports.push({ report: this.groups.find(({ id }) => id === groupId)?.name, files, notes, format });
    return format === "pdf" ? 2 : 0;
  };
  automatic: AutomaticStatus = { folders: [], paused: false, pausedUntilMs: null, scheduled: false, running: false, nextMs: null, held: null };
  getAutomaticStatus = async () => ({
    ...this.automatic,
    folders: this.roots
      .filter((root) => root.watched)
      .map((root) => ({ rootId: root.id, state: this.automatic.paused ? ("paused" as const) : ("watching" as const) })),
  });
  setWatched = async (rootId: number, on: boolean) => {
    const root = this.#root(rootId);
    root.watched = on;
    return { ...root };
  };

  formerPlaces: FormerPlace[] = [];
  findFormerPlaces = async (text: string) =>
    this.formerPlaces.filter((place) => place.name.toLowerCase().includes(text.toLowerCase()));

  // Rules
  rules: FileRule[] = [];
  /** Files that the rules say nothing about any more. */
  dismissed: number[] = [];
  #rulePreview: { id: number; choices: string } | null = null;
  listRules = async (): Promise<FileRules> => {
    const on = new Set(this.rules.filter((rule) => rule.on).map((rule) => rule.choices.folder));
    return { rules: [...this.rules], lost: 0, roots: this.roots.filter((root) => on.has(root.id)) };
  };
  listRuleFolders = async () => this.roots.map(({ id, displayPath }) => ({ id, displayPath }));
  saveRule = async (ruleId: number | null, choices: RuleChoices) => {
    if (choices.name.trim() === "") throw fail("INVALID_INPUT", "Give the rule a name.");
    this.#ids += 1;
    const id = ruleId ?? this.#ids;
    const rule: FileRule = { id, on: false, text: `When a file appears in ${this.#root(choices.folder).displayPath}.`, choices, problems: [], circle: [] };
    this.rules = [...this.rules.filter((each) => each.id !== id), rule];
    return id;
  };
  deleteRule = async (ruleId: number) => {
    this.rules = this.rules.filter((rule) => rule.id !== ruleId);
  };
  #matching = (choices: RuleChoices) =>
    this.files.filter(
      (file) =>
        file.displayFolder === this.#root(choices.folder).displayPath &&
        !this.dismissed.includes(file.id) &&
        (choices.types.length === 0 || choices.types.includes(file.extension)),
    );
  previewRule = async (choices: RuleChoices): Promise<RulePreview> => {
    this.#ids += 1;
    this.#rulePreview = { id: this.#ids, choices: JSON.stringify(choices) };
    const files = this.#matching(choices);
    const { action } = choices;
    return {
      id: this.#ids,
      text: "",
      files: files.slice(0, 100).map((file) => ({
        fileId: file.id,
        name: file.name,
        displayFolder: file.displayFolder,
        newFolder: action.kind === "move" ? action.to : null,
        newName: action.kind === "tell" ? null : file.name,
        renamed: false,
        problem: null,
      })),
      matches: files.length,
      unknown: 0,
      cancelled: false,
    };
  };
  cancelRulePreview = async () => {};
  turnRuleOn = async (ruleId: number, previewId: number) => {
    const rule = this.rules.find((each) => each.id === ruleId);
    if (this.#rulePreview?.id !== previewId || this.#rulePreview.choices !== JSON.stringify(rule?.choices)) {
      throw fail("INVALID_INPUT", "The rule was changed since its preview. Preview it again.");
    }
    this.rules = this.rules.map((each) => (each.id === ruleId ? { ...each, on: true } : each));
  };
  turnRuleOff = async (ruleId: number) => {
    this.rules = this.rules.map((each) => (each.id === ruleId ? { ...each, on: false } : each));
  };
  getRuleSuggestions = async (rootId: number): Promise<RuleSuggestions> => {
    const items: PlanItem[] = [];
    const files: RuleSuggestions["files"] = [];
    const told: RuleSuggestions["told"] = [];
    for (const { on, choices } of this.rules) {
      if (!on || choices.folder !== rootId) continue;
      for (const file of this.#matching(choices)) {
        if (choices.action.kind === "tell") {
          told.push({ rule: choices.name, file });
          continue;
        }
        files.push({ fileId: file.id, rule: choices.name });
        const newFolder = choices.action.kind === "move" ? choices.action.to : "";
        items.push({ number: items.length, name: file.name, folder: "", newFolder, newName: file.name, renamed: false, problem: null });
      }
    }
    this.#ids += 1;
    const plan: MovePlan = { id: this.#ids, folder: this.#root(rootId).displayPath, by: "rules", items, more: false };
    this.#plan = plan;
    return { plan, files, told, unknown: 0, broken: [] };
  };
  dismissRuleFiles = async (fileIds: number[]) => {
    this.dismissed.push(...fileIds);
  };
  pauseAutomatic = async (minutes: number | null) => {
    this.automatic.paused = true;
    this.automatic.pausedUntilMs = minutes === null ? null : this.#now + minutes * 60_000;
  };
  resumeAutomatic = async () => {
    this.automatic.paused = false;
  };
  /** A scan that the schedule starts by itself. */
  startBySchedule(root: Root): void {
    const job = this.#begin(root);
    for (const each of this.jobs) if (each.id === job.id) each.automatic = true;
  }
  opened: number[] = [];
  privateFolders: PrivateFolder[] = [];
  getRecentFiles = async () => {
    const remembersOpened = this.settings["privacy.rememberOpened"] === "on";
    const isPrivate = (file: FileDetails) =>
      this.privateFolders.some(({ displayPath }) => file.displayFolder.startsWith(displayPath));
    const recent = (file: FileDetails, kind: RecentFile["kind"]): RecentFile => ({ file, kind, atMs: this.#now });
    const shown = this.files.filter((file) => !isPrivate(file));
    const opened = shown.filter((file) => remembersOpened && this.opened.includes(file.id));
    const changed = shown.filter((file) => !opened.includes(file));
    const files = [...opened.map((file) => recent(file, "opened")), ...changed.slice(0, 5).map((file) => recent(file, "changed"))];
    const more = changed.length > 5 ? [{ displayFolder: changed[5]?.displayFolder ?? "", files: changed.length - 5 }] : [];
    return {
      groups: files.length > 0 ? [{ period: "today" as const, files, more }] : [],
      often: [],
      remembersOpened,
      cut: false,
    };
  };
  forgetOpenedFiles = async () => {
    this.opened = [];
  };
  listPrivateFolders = async () => [...this.privateFolders];
  addPrivateFolder = async () => {
    const root = this.roots[0];
    if (root) this.privateFolders.push({ id: 1, displayPath: root.displayPath });
    return root !== undefined;
  };
  removePrivateFolder = async (folderId: number) => {
    this.privateFolders = this.privateFolders.filter(({ id }) => id !== folderId);
  };
  hardware: Hardware = {
    memory: 17_019_572_224,
    memoryAvailable: 6_442_450_944,
    processor: "Example Processor 9000",
    cores: 6,
    threads: 12,
    graphics: [
      { name: "Example Graphics 600", memory: 134_217_728, status: "ready" },
      { name: "Example Graphics 4000", memory: 4_294_967_296, status: "disabled" },
    ],
    disk: 511_035_944_960,
    diskFree: 259_845_521_408,
  };
  getHardware = async () => this.hardware;
  resetIndex = async () => {
    this.roots = [];
    this.jobs = [];
    this.files = [];
    this.settings = allSettings();
  };
}
