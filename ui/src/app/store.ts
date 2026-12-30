import { toAppError, type Core } from "../bridge/core";
import type { AppError, RebuildResult, Root, ScanJob, Settings } from "../bridge/types";
import { isSupported, settingValue, type SettingKey } from "../shared/settings";

export type Notice = { id: number; kind: "error" | "info"; text: string };

export type State = {
  phase: "loading" | "ready" | "failed";
  /** Why nothing can be shown, when the phase is "failed". */
  failure: AppError | null;
  settings: Settings;
  /** Changes to settings the core does not support. They last until the window closes. */
  session: Settings;
  roots: readonly Root[];
  /** Newest first. */
  jobs: readonly ScanJob[];
  olderJobs: string | null;
  /** Folders waiting for the running scan to finish, because one scan runs at a time. */
  waiting: readonly number[];
  notice: Notice | null;
  /** Goes up when the files in the index may have changed. */
  revision: number;
};

const EMPTY: State = {
  phase: "loading",
  failure: null,
  settings: {},
  session: {},
  roots: [],
  jobs: [],
  olderJobs: null,
  waiting: [],
  notice: null,
  revision: 0,
};

const POLL_MS = 500;
/** Counting files is dearer than reading progress, so it happens on every fourth poll. */
const POLLS_PER_COUNT = 4;

export function isActive(job: ScanJob): boolean {
  return job.state === "running" || job.state === "paused";
}

/**
 * What the interface knows about folders, scans and settings. While a scan is active it asks for
 * progress; the rest of the time it asks for nothing.
 */
export class Store {
  readonly core: Core;
  #state = EMPTY;
  readonly #listeners = new Set<() => void>();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #polls = 0;
  #starting = false;
  #notices = 0;

  constructor(core: Core) {
    this.core = core;
  }

  readonly getState = (): State => this.#state;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  #set(change: Partial<State>): void {
    this.#state = { ...this.#state, ...change };
    for (const listener of this.#listeners) listener();
  }

  get activeJob(): ScanJob | undefined {
    return this.#state.jobs.find(isActive);
  }

  #loading: Promise<void> | undefined;
  #checked = false;
  #rebuilt: RebuildResult | undefined;

  /** Reads everything the interface needs before it can show a screen. */
  load(): Promise<void> {
    this.#loading ??= this.#load().finally(() => {
      this.#loading = undefined;
    });
    return this.#loading;
  }

  /** Goes back to the loading phase. The app then calls `load`. */
  readonly reload = (): void => this.#set({ phase: "loading", failure: null });

  async #load(): Promise<void> {
    this.#checked = false;
    try {
      const [settings, roots, jobs] = await Promise.all([
        this.core.getSettings(),
        this.core.listRoots(),
        this.core.listScanJobs(),
      ]);
      this.#set({
        phase: "ready",
        settings,
        roots,
        jobs: jobs.items,
        olderJobs: jobs.nextCursor,
        revision: this.#state.revision + 1,
      });
      this.#watch();
      this.#afterRebuild();
    } catch (problem) {
      this.#set({ phase: "failed", failure: toAppError(problem) });
    }
  }

  /** Looks for changes in the folders that were scanned before, if the person wants that. */
  checkOnOpen(): void {
    if (this.#checked) return;
    this.#checked = true;
    const { settings, roots } = this.#state;
    if (!isSupported(settings, "scan.onOpen") || settingValue(settings, "scan.onOpen") !== "on") return;
    void this.scan(roots.filter((root) => root.lastScanMs !== null).map((root) => root.id));
  }

  notify(kind: Notice["kind"], text: string): void {
    this.#notices += 1;
    this.#set({ notice: { id: this.#notices, kind, text } });
  }

  readonly dismiss = (): void => this.#set({ notice: null });

  /** Turns any problem into an `AppError`. A damaged index replaces every screen, because nothing else can work. */
  readonly explain = (problem: unknown): AppError => {
    const error = toAppError(problem);
    if (error.code === "INDEX_DAMAGED") this.#set({ phase: "failed", failure: error });
    return error;
  };

  /** Runs `action` and shows any problem to the person. Returns whether it worked. */
  async attempt(action: () => Promise<unknown>): Promise<boolean> {
    try {
      await action();
      return true;
    } catch (problem) {
      this.notify("error", this.explain(problem).message);
      return false;
    }
  }

  // Folders

  /** Opens the system's folder picker. Returns the new folder, or null if the person cancelled. */
  async addFolder(): Promise<Root | null> {
    const root = await this.core.addRoot();
    if (root) await this.#readRoots();
    return root;
  }

  async removeFolder(rootId: number): Promise<void> {
    await this.core.removeRoot(rootId);
    this.#set({
      waiting: this.#state.waiting.filter((id) => id !== rootId),
      jobs: this.#state.jobs.filter((job) => job.rootId !== rootId),
    });
    await this.#readRoots();
  }

  async #readRoots(): Promise<void> {
    const roots = await this.core.listRoots();
    this.#set({ roots, revision: this.#state.revision + 1 });
  }

  // Scans

  /** Scans the folders one after another. */
  async scan(rootIds: readonly number[]): Promise<void> {
    const busy = new Set([...this.#state.waiting, this.activeJob?.rootId]);
    const added = rootIds.filter((id) => !busy.has(id));
    this.#set({ waiting: [...this.#state.waiting, ...added] });
    await this.#startNext();
  }

  async #startNext(): Promise<void> {
    const next = this.#state.waiting[0];
    if (this.#starting || this.activeJob || next === undefined) return;
    this.#starting = true;
    let blocked = false;
    try {
      const job = await this.core.startScan(next);
      // The job goes in first, so there is no moment when nothing seems to be running or waiting.
      this.#putJobs([job]);
      this.#set({ waiting: this.#state.waiting.filter((id) => id !== next) });
      await this.#readRoots();
    } catch (problem) {
      const error = toAppError(problem);
      // Another scan got in first. The folder keeps its place and starts after it.
      blocked = error.code === "ALREADY_RUNNING";
      if (!blocked) {
        this.#set({ waiting: this.#state.waiting.filter((id) => id !== next) });
        this.notify("error", error.message);
      }
    } finally {
      this.#starting = false;
    }
    if (blocked || this.activeJob) this.#watch(true);
    else await this.#startNext();
  }

  /** Finds exact copies in every folder. Nothing waits for its turn here: a running scan refuses it. */
  async findCopies(): Promise<void> {
    await this.attempt(async () => {
      this.#putJobs([await this.core.findDuplicates()]);
      this.#watch();
    });
  }

  async pauseOrResume(): Promise<void> {
    const job = this.activeJob;
    if (!job) return;
    await this.attempt(async () => {
      const ask = job.state === "paused" ? this.core.resumeScan : this.core.pauseScan;
      this.#putJobs([await ask(job.id)]);
      await this.#readRoots();
      this.#watch();
    });
  }

  /** Stops the running scan and forgets the folders that were waiting for it. */
  async cancel(): Promise<void> {
    const job = this.activeJob;
    this.#set({ waiting: [] });
    if (!job) return;
    await this.attempt(async () => {
      this.#putJobs([await this.core.cancelScan(job.id)]);
      await this.#readRoots();
      this.#watch();
    });
  }

  async loadOlderJobs(): Promise<void> {
    const cursor = this.#state.olderJobs;
    if (!cursor) return;
    await this.attempt(async () => {
      const page = await this.core.listScanJobs(cursor);
      this.#putJobs(page.items);
      this.#set({ olderJobs: page.nextCursor });
    });
  }

  #putJobs(changed: readonly ScanJob[]): void {
    const jobs = new Map(this.#state.jobs.map((job) => [job.id, job]));
    for (const job of changed) jobs.set(job.id, job);
    this.#set({ jobs: [...jobs.values()].toSorted((a, b) => b.id - a.id) });
  }

  #watch(force = false): void {
    clearTimeout(this.#timer);
    if (force || this.activeJob) this.#timer = setTimeout(() => void this.#poll(), POLL_MS);
  }

  async #poll(): Promise<void> {
    const before = this.activeJob;
    try {
      const page = await this.core.listScanJobs();
      this.#putJobs(page.items);
      this.#polls += 1;
      const ended = before && this.activeJob?.id !== before.id;
      if (ended || this.#polls % POLLS_PER_COUNT === 0) await this.#readRoots();
    } catch (problem) {
      if (this.explain(problem).code === "INDEX_DAMAGED") return;
      // Busy for a moment: the next poll asks again.
    }
    this.#watch();
    await this.#startNext();
  }

  /** Stops asking for progress. The scan itself carries on. */
  stop(): void {
    clearTimeout(this.#timer);
  }

  // Settings

  settingValue(key: SettingKey): string {
    return this.#state.session[key] ?? settingValue(this.#state.settings, key);
  }

  /** Applies at once, before the core has stored it. */
  async setSetting(key: SettingKey, value: string): Promise<void> {
    const { settings, session } = this.#state;
    const before = settings[key];
    if (before === undefined) {
      this.#set({ session: { ...session, [key]: value } });
      return;
    }
    this.#set({ settings: { ...settings, [key]: value } });
    try {
      await this.core.setSetting(key, value);
    } catch (problem) {
      this.#set({ settings: { ...this.#state.settings, [key]: before } });
      this.notify("error", `That setting was not saved. ${toAppError(problem).message}`);
    }
  }

  // Index

  async resetIndex(): Promise<void> {
    clearTimeout(this.#timer);
    await this.core.resetIndex();
    this.#set({ ...EMPTY, revision: this.#state.revision + 1 });
  }

  /** Replaces a damaged index, then opens the new one. */
  async rebuildIndex(): Promise<void> {
    clearTimeout(this.#timer);
    this.#rebuilt = await this.core.rebuildIndex();
    this.#set({ ...EMPTY, revision: this.#state.revision + 1 });
  }

  /** Scans again only if every skip rule was kept: otherwise it could read what the person had left out. */
  #afterRebuild(): void {
    const result = this.#rebuilt;
    this.#rebuilt = undefined;
    if (!result) return;
    if (result.foldersKept && result.rulesKept && result.settingsKept) {
      this.notify("info", "The index was rebuilt. Your folders are being scanned again.");
      void this.scan(this.#state.roots.map((root) => root.id));
      return;
    }
    const lost = [
      !result.foldersKept && "folders",
      !result.rulesKept && "skip rules",
      !result.settingsKept && "settings",
    ].filter(Boolean);
    this.notify(
      "error",
      `The index was rebuilt, but not all of these could be read: ${lost.join(", ")}. Check them, then scan again.`,
    );
  }
}
