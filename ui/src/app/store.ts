import { toAppError, type Core } from "../bridge/core";
import type { AiStatus, AppError, FormerPlace, MeaningSummary, ModelProblem, RebuildResult, Root, ScanJob, Settings, TextSummary } from "../bridge/types";
import type { Profile } from "../bridge/profile";
import type { VaultView } from "../bridge/vault";
import type { Transcribing, VoiceStatus } from "../bridge/voice";
import { chooseFormats, formatCount, type Clock, type SizeUnits } from "../shared/format";
import { KEPT, SETTINGS, isSupported, settingValue, type SettingKey } from "../shared/settings";

export type Notice = { id: number; kind: "error" | "info"; text: string };

/** A search for where a file went. It is kept until the app closes, and is not written down. */
export type Looking = {
  text: string;
  state: "looking" | "done" | "failed";
  places: readonly FormerPlace[];
  /** Why it did not work. */
  problem: string;
  /** The revision of the index that was asked. */
  revision: number;
  /** Whether the person has seen how it ended. */
  seen: boolean;
};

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
  notice: Notice | null;
  /** Null when this version does not read documents. Nothing about their text is shown then. */
  texts: TextSummary | null;
  /** Null when this version cannot search by meaning. */
  meaning: MeaningSummary | null;
  /** Null when this version comes without AI. Nothing about it is shown then. */
  ai: AiStatus | null;
  /** Null until the person has given a name. */
  profile: Profile | null;
  /** Null until it was asked for. */
  vault: VaultView | null;
  /** Null when this version comes without voice. */
  voice: VoiceStatus | null;
  transcribing: Transcribing | null;
  /** Goes up when the files in the index may have changed. */
  revision: number;
  /** Goes up when tags or collections were changed here. */
  library: number;
  /** Whether this version can move files. */
  organise: boolean;
  looking: Looking | null;
};

const EMPTY: State = {
  phase: "loading",
  failure: null,
  settings: {},
  session: {},
  roots: [],
  jobs: [],
  olderJobs: null,
  notice: null,
  texts: null,
  meaning: null,
  ai: null,
  profile: null,
  vault: null,
  voice: null,
  transcribing: null,
  revision: 0,
  library: 0,
  organise: false,
  looking: null,
};

const POLL_MS = 500;
/** With a schedule or a watched folder, scans can start without the interface. */
const POLL_IDLE_MS = 5000;
/** Counting files is dearer than reading progress, so it happens on every fourth poll. */
const POLLS_PER_COUNT = 4;

/** Whoever was born on 29 February has it on the 28th in other years. */
export function isBirthday(birthDate: string, now: Date): boolean {
  const [, month = 0, day = 0] = birthDate.split("-").map(Number);
  const last = new Date(now.getFullYear(), month, 0).getDate();
  return now.getMonth() + 1 === month && now.getDate() === Math.min(day, last);
}

export function isActive(job: ScanJob): boolean {
  return job.state === "running" || job.state === "paused";
}

/** Has not ended yet. */
export function isOpen(job: ScanJob): boolean {
  return isActive(job) || job.state === "queued";
}

/** The jobs that have not ended, in the order in which they run. */
export function openJobs(jobs: readonly ScanJob[]): ScanJob[] {
  return jobs.filter(isOpen).toSorted((a, b) => Number(isActive(b)) - Number(isActive(a)) || a.id - b.id);
}

/**
 * What the interface knows about folders, jobs and settings. While a job runs or waits it asks for
 * progress. The rest of the time it asks for nothing, or now and then whether a scan started by itself. The queue itself is in the core.
 */
export class Store {
  readonly core: Core;
  #state = EMPTY;
  readonly #listeners = new Set<() => void>();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #polls = 0;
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
    if (change.settings) {
      chooseFormats(settingValue(change.settings, "general.clock") as Clock, settingValue(change.settings, "general.sizeUnits") as SizeUnits);
    }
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
      const [settings, roots, jobs, texts, loose, meaning, ai, vault, voice, transcribing, profile] = await Promise.all([
        this.core.getSettings(),
        this.core.listRoots(),
        this.core.listScanJobs(),
        this.core.getTextSummary(),
        this.core.listLooseFolders(),
        this.core.getMeaningSummary(),
        this.core.getAiStatus(),
        this.core.getVault(),
        this.core.getVoice(),
        this.core.getTranscribing(),
        this.core.getProfile(),
      ]);
      this.#set({
        phase: "ready",
        settings,
        roots,
        jobs: jobs.items,
        texts,
        meaning,
        ai,
        profile,
        vault,
        voice,
        transcribing,
        olderJobs: jobs.nextCursor,
        revision: this.#state.revision + 1,
        organise: loose !== null,
        // After the lock, or another index, an old answer is not shown.
        looking: null,
      });
      this.#watch();
      if (ai?.adding.length) void this.attempt(() => this.#readAi());
      if (voice?.adding.length) void this.attempt(() => this.#readVoice());
      if (transcribing?.now) void this.attempt(() => this.#readTranscribing());
      this.#afterRebuild();
    } catch (problem) {
      this.#set({ phase: "failed", failure: toAppError(problem) });
    }
  }

  /** Looks for changes in the folders that were scanned before, if the person wants that. */
  checkOnOpen(): void {
    if (this.#checked) return;
    this.#checked = true;
    this.#wish();
    const { settings, roots } = this.#state;
    if (isSupported(settings, "privacy.updateCheck") && settingValue(settings, "privacy.updateCheck") === "on") void this.#askForUpdate();
    if (!isSupported(settings, "scan.onOpen") || settingValue(settings, "scan.onOpen") !== "on") return;
    void this.scan(roots.filter((root) => root.lastScanMs !== null).map((root) => root.id));
  }

  #wished = false;

  /** Once in a run of the app, on the day. */
  #wish(now = new Date()): void {
    const { profile } = this.#state;
    if (this.#wished || !profile?.birthDate || !isBirthday(profile.birthDate, now)) return;
    this.#wished = true;
    this.notify("info", `Happy birthday, ${profile.name}!`);
  }

  async saveProfile(change: Partial<Omit<Profile, "finished">>): Promise<void> {
    const { name, birthDate, picture } = { name: "", birthDate: null, picture: null, ...this.#state.profile, ...change };
    this.#set({ profile: await this.core.saveProfile({ name, birthDate, picture }) });
  }

  async finishSetup(): Promise<void> {
    this.#set({ profile: await this.core.finishSetup() });
  }

  /** By itself, so being offline is not worth a message. */
  async #askForUpdate(): Promise<void> {
    try {
      const { newer } = await this.core.checkForUpdate(false);
      if (newer) this.notify("info", `Neofile ${newer} is there. You get it in Settings, under About.`);
    } catch {
      // The person can ask in Settings, and is told there why it did not work.
    }
  }

  notify(kind: Notice["kind"], text: string): void {
    this.#notices += 1;
    this.#set({ notice: { id: this.#notices, kind, text } });
  }

  readonly dismiss = (): void => this.#set({ notice: null });

  /** Turns any problem into an `AppError`. A damaged index, or the lock, replaces every screen, because nothing else can work. */
  readonly explain = (problem: unknown): AppError => {
    const error = toAppError(problem);
    if (error.code === "INDEX_DAMAGED" || error.code === "LOCKED") this.#set({ phase: "failed", failure: error });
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

  /** Opens the system's folder picker, where several can be selected. Returns the new folders, and why others were not added. */
  async addFolders(): Promise<{ added: readonly Root[]; problem: string | null }> {
    const picked = await this.core.addRoots();
    if (!picked) return { added: [], problem: null };
    const { added, refused } = picked;
    if (added.length > 0) await this.#readRoots();
    const first = refused[0];
    if (!first) return { added, problem: null };
    if (refused.length === 1 && added.length === 0) return { added, problem: first.message };
    const count = refused.length === 1 ? `${first.name} was not added` : `${formatCount(refused.length, "folder")} were not added. The first is ${first.name}`;
    return { added, problem: `${count}. ${first.message}` };
  }

  async removeFolder(rootId: number): Promise<void> {
    await this.core.removeRoot(rootId);
    this.#set({ jobs: this.#state.jobs.filter((job) => job.rootId !== rootId), looking: null });
    await this.#readRoots();
  }

  /** Looks for where a file went. It goes on when the person leaves the page. A newer question replaces an older one. */
  async look(text: string): Promise<void> {
    const asked: Looking = { text, state: "looking", places: [], problem: "", revision: this.#state.revision, seen: false };
    this.#set({ looking: asked });
    let ended: Looking;
    try {
      ended = { ...asked, state: "done", places: await this.core.findFormerPlaces(text) };
    } catch (problem) {
      ended = { ...asked, state: "failed", problem: this.explain(problem).message };
    }
    if (this.#state.looking === asked) this.#set({ looking: ended });
  }

  readonly sawLooking = (): void => {
    const { looking } = this.#state;
    if (looking) this.#set({ looking: { ...looking, seen: true } });
  };

  /** Has a folder scanned by itself when something in it changes. */
  async setWatched(rootId: number, on: boolean): Promise<void> {
    await this.attempt(async () => {
      const changed = await this.core.setWatched(rootId, on);
      this.#set({ roots: this.#state.roots.map((root) => (root.id === rootId ? changed : root)) });
      this.#watch();
    });
  }

  async #readRoots(): Promise<void> {
    const [roots, texts, meaning] = await Promise.all([
      this.core.listRoots(),
      this.core.getTextSummary(),
      this.core.getMeaningSummary(),
    ]);
    this.#set({ roots, texts, meaning, revision: this.#state.revision + 1 });
  }

  // Jobs

  /** Scans the folders one after another. A folder that is already waiting is not added again. */
  async scan(rootIds: readonly number[]): Promise<void> {
    for (const id of rootIds) {
      // One after another, so that they run in this order.
      // oxlint-disable-next-line no-await-in-loop
      await this.attempt(async () => this.#putJobs([await this.core.startScan(id)]));
    }
    if (rootIds.length > 0) await this.attempt(() => this.#readRoots());
    this.#watch();
  }

  /** Finds exact copies in every folder, after whatever runs now. */
  async findCopies(): Promise<void> {
    await this.attempt(async () => {
      this.#putJobs([await this.core.findDuplicates()]);
      this.#watch();
    });
  }

  /** Reads the text of new and changed documents, after whatever runs now. */
  async readDocuments(): Promise<void> {
    await this.attempt(async () => {
      this.#putJobs([await this.core.readDocuments()]);
      this.#watch();
    });
  }

  /** Switching it off removes all text from the index at once. */
  async setContents(on: boolean): Promise<void> {
    await this.setSetting("search.contents", on ? "on" : "off");
    if (on) await this.readDocuments();
    await this.attempt(() => this.#readRoots());
  }

  // AI

  /** Goes on where it stopped, after whatever runs now. */
  async prepareMeaning(): Promise<void> {
    await this.attempt(async () => this.follow(await this.core.prepareMeaning()));
  }

  /** Switching it off removes everything that was prepared at once. */
  async setMeaning(on: boolean): Promise<void> {
    await this.setSetting("search.meaning", on ? "on" : "off");
    await this.attempt(async () => {
      await this.#readRoots();
      // The core starts by itself when it can.
      this.#putJobs((await this.core.listScanJobs()).items);
      this.#watch();
    });
  }

  /** Copies the chosen file, and asks how far it is until it has ended. */
  async addModel(chosenId: number): Promise<void> {
    await this.core.addModel(chosenId);
    await this.#readAi();
  }

  async downloadModel(modelId: string): Promise<void> {
    await this.core.downloadModel(modelId);
    await this.#readAi();
  }

  async discardDownload(modelId: string): Promise<void> {
    await this.attempt(async () => {
      await this.core.discardDownload(modelId);
      await this.#readAi();
    });
  }

  async cancelAddingModel(modelId: string): Promise<void> {
    await this.attempt(async () => {
      await this.core.cancelAddingModel(modelId);
      await this.#readAi();
    });
  }

  async removeModel(modelId: string): Promise<void> {
    await this.core.removeModel(modelId);
    await this.#readAi();
    await this.#readRoots();
  }

  #aiTimer: ReturnType<typeof setTimeout> | undefined;

  async #readAi(): Promise<void> {
    clearTimeout(this.#aiTimer);
    const ai = await this.core.getAiStatus();
    const before = this.#state.ai?.adding ?? [];
    this.#set({ ai });
    clearTimeout(this.#aiTimer);
    if (ai?.adding.length) this.#aiTimer = setTimeout(() => void this.attempt(() => this.#readAi()), POLL_MS);
    if (ai && this.#tellEnded(before, ai)) {
      // A new model for search starts a job by itself.
      this.#putJobs((await this.core.listScanJobs()).items);
      await this.#readRoots();
      this.#watch();
    }
  }

  /** Says what became of the models that were being added. The person may be on another screen. Returns whether one was added. */
  #tellEnded(
    before: readonly { id: string; name: string }[],
    now: { adding: readonly { id: string }[]; models: readonly { id: string; here: boolean }[]; problems: readonly ModelProblem[] },
  ): boolean {
    const ended = before.filter(({ id }) => !now.adding.some((each) => each.id === id));
    const added = ended.filter(({ id }) => now.models.some((model) => model.id === id && model.here));
    const failed = now.problems.filter(({ id }) => ended.some((each) => each.id === id));
    if (added.length > 0) this.notify("info", `${added.map(({ name }) => name).join(" and ")} ${added.length > 1 ? "were" : "was"} added.`);
    for (const { name, text } of failed) this.notify("error", `${name} was not added. ${text}`);
    return added.length > 0;
  }

  /** Shows the progress of a job that was started elsewhere. */
  follow(job: ScanJob): void {
    this.#putJobs([job]);
    this.#watch();
  }

  /** Moves files back to where they were. */
  undoChange(changeId: number): Promise<boolean> {
    return this.attempt(async () => this.follow(await this.core.undoChange(changeId)));
  }

  /** Another choice reads documents with scanned pages again. Text that was found before stays until then. */
  async setScans(languages: string): Promise<void> {
    await this.setSetting("scan.ocr", languages);
    if (languages !== "off") await this.readDocuments();
  }

  /** Text that was found in photos stays when this is switched off. */
  async setPhotos(on: boolean): Promise<void> {
    await this.setSetting("scan.photos", on ? "on" : "off");
    if (on) await this.readDocuments();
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

  /** Stops these jobs, or takes them out of the queue. What a job found so far is kept. */
  async cancel(jobs: readonly ScanJob[]): Promise<void> {
    await this.attempt(async () => {
      // The ones that wait go first, so that none of them starts when the running one ends.
      for (const job of openJobs(jobs).toReversed()) {
        // oxlint-disable-next-line no-await-in-loop
        this.#putJobs([await this.core.cancelScan(job.id)]);
      }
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

  #watch(): void {
    clearTimeout(this.#timer);
    const busy = this.#state.jobs.some(isOpen);
    const alone = settingValue(this.#state.settings, "scan.schedule") !== "off" || this.#state.roots.some((root) => root.watched);
    if (!busy && !alone) return;
    this.#timer = setTimeout(() => void this.#poll(), busy ? POLL_MS : POLL_IDLE_MS);
  }

  async #poll(): Promise<void> {
    const before = this.#state.jobs.filter(isOpen).length;
    const newest = this.#state.jobs[0]?.id;
    try {
      let page = await this.core.listScanJobs();
      const items = [...page.items];
      // The oldest job runs first. With a hundred folders or more it is on a later page.
      const oldest = this.#state.jobs.findLast(isOpen)?.id ?? Infinity;
      while (page.nextCursor && (items.at(-1)?.id ?? 0) > oldest) {
        // oxlint-disable-next-line no-await-in-loop
        page = await this.core.listScanJobs(page.nextCursor);
        items.push(...page.items);
      }
      this.#putJobs(items);
      this.#polls += 1;
      const open = this.#state.jobs.filter(isOpen).length;
      const news = open < before || this.#state.jobs[0]?.id !== newest;
      if (news || (open > 0 && this.#polls % POLLS_PER_COUNT === 0)) await this.#readRoots();
    } catch (problem) {
      if (this.explain(problem).code === "INDEX_DAMAGED") return;
      // Busy for a moment: the next poll asks again.
    }
    this.#watch();
  }

  /** Stops asking for progress. The scan itself carries on. */
  stop(): void {
    clearTimeout(this.#aiTimer);
    clearTimeout(this.#voiceTimer);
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
      // Switched off means that nothing is kept, here too.
      const kept = KEPT.find(([name, keeps]) => name === key && keeps !== value)?.[2];
      if (kept) this.#set({ settings: { ...this.#state.settings, [kept]: SETTINGS[kept].fallback } });
      if (key === "scan.schedule") this.#watch();
      // The core has forgotten the old places.
      if (key === "privacy.rememberMoved" && value === "off") this.#set({ looking: null });
    } catch (problem) {
      this.#set({ settings: { ...this.#state.settings, [key]: before } });
      this.notify("error", `That setting was not saved. ${toAppError(problem).message}`);
    }
  }

  /** One after the other. The first that is not saved stops the rest, and is told once. */
  async setSettings(changes: readonly (readonly [SettingKey, string])[]): Promise<void> {
    for (const [key, value] of changes) {
      await this.setSetting(key, value);
      if (this.settingValue(key) !== value) return;
    }
  }

  /** Takes over what a file with settings holds. */
  async applyImport(importId: number, allowWeaker: boolean): Promise<void> {
    this.#set({ settings: await this.core.applyImport(importId, allowWeaker), session: {} });
    this.#watch();
    this.notify("info", "The settings were imported.");
  }

  async resetSettings(): Promise<void> {
    this.#set({ settings: await this.core.resetSettings(), session: {} });
    this.#watch();
    this.notify("info", "All settings are back to how they were at first.");
  }

  // Voice

  async downloadVoiceModel(modelId: string): Promise<void> {
    await this.core.downloadVoiceModel(modelId);
    await this.#readVoice();
  }

  async cancelVoiceDownload(modelId: string): Promise<void> {
    await this.attempt(async () => {
      await this.core.cancelVoiceDownload(modelId);
      await this.#readVoice();
    });
  }

  async removeVoiceModel(modelId: string): Promise<void> {
    await this.core.removeVoiceModel(modelId);
    await this.#readVoice();
  }

  #voiceTimer: ReturnType<typeof setTimeout> | undefined;

  /** Asks again until a download has ended. */
  async #readVoice(): Promise<void> {
    clearTimeout(this.#voiceTimer);
    const voice = await this.core.getVoice();
    const before = this.#state.voice?.adding ?? [];
    this.#set({ voice });
    clearTimeout(this.#voiceTimer);
    if (voice) this.#tellEnded(before, voice);
    if (voice?.adding.length) this.#voiceTimer = setTimeout(() => void this.attempt(() => this.#readVoice()), POLL_MS);
  }

  async transcribe(fileId: number, language: "en" | "hi"): Promise<void> {
    await this.core.transcribeFile(fileId, language);
    await this.#readTranscribing();
  }

  async cancelTranscript(fileId: number): Promise<void> {
    await this.attempt(async () => {
      await this.core.cancelTranscript(fileId);
      await this.#readTranscribing();
    });
  }

  #transcribingTimer: ReturnType<typeof setTimeout> | undefined;

  /** Asks again until all of them are done, and tells about each. */
  async #readTranscribing(): Promise<void> {
    clearTimeout(this.#transcribingTimer);
    const told = this.#state.transcribing?.ended.at(-1)?.number ?? 0;
    const transcribing = await this.core.getTranscribing();
    this.#set({ transcribing });
    for (const { number, name, problem, partial } of transcribing?.ended ?? []) {
      if (number <= told) continue;
      if (problem) this.notify("error", `“${name}” was not transcribed. ${problem}`);
      else this.notify("info", `“${name}” was transcribed.${partial ? " Some of its sound could not be read." : ""}`);
      this.libraryChanged();
    }
    if (transcribing?.now) {
      this.#transcribingTimer = setTimeout(() => void this.attempt(() => this.#readTranscribing()), POLL_MS);
    }
  }

  // Vault

  async readVault(): Promise<void> {
    this.#set({ vault: await this.core.getVault() });
  }

  /** It can lock by itself, and so can the window. */
  async checkLock(): Promise<void> {
    try {
      const { locked } = await this.core.getLock();
      if (locked) this.reload();
      else await this.readVault();
    } catch {
      // The next check, or the next thing the person does, says what is wrong.
    }
  }

  /** A file left the index because its original was deleted. */
  filesChanged = (): void => this.#set({ revision: this.#state.revision + 1 });

  // Tags and collections

  libraryChanged = (): void => this.#set({ library: this.#state.library + 1 });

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
      if (result.libraryKept) this.notify("info", "The index was rebuilt. Your folders are being scanned again.");
      else this.notify("error", "The index was rebuilt, but some saved searches, tags or collections could not be read. Your folders are being scanned again.");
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
      `The index was rebuilt, but some ${lost.join(" and ")} could not be read. Check them, then scan again.`,
    );
  }
}
