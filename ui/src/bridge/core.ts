import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow, type Window } from "@tauri-apps/api/window";
import type {
  AddedRoots,
  AiStatus,
  AiTask,
  AiWork,
  AppError,
  ArchivePage,
  AutomaticStatus,
  ChosenModel,
  ContentHit,
  Change,
  ChangeItem,
  CopyRow,
  DuplicateGroup,
  DuplicateSummary,
  Exclusion,
  ExclusionKind,
  ExportChoices,
  CompareOptions,
  Comparison,
  EmptyFolder,
  Hardware,
  FileDates,
  FileDetails,
  FileRules,
  FormerPlace,
  FileGroup,
  FileRow,
  GroupFile,
  GroupKind,
  ImportPreview,
  KeptTalk,
  LooseFolder,
  MeaningSummary,
  MovePlan,
  Page,
  PrivacyStatus,
  PrivateFolder,
  Question,
  RebuildResult,
  RecentFiles,
  ReportFormat,
  Root,
  RuleChoices,
  RuleFolder,
  RulePreview,
  RuleSuggestions,
  SavedChoices,
  SavedSearch,
  ScanError,
  ScanJob,
  SettingsBackup,
  SearchQuery,
  Settings,
  SimilarGroup,
  SortBy,
  SpaceLevel,
  SpaceMap,
  StorageHistory,
  StorageSummary,
  Suggestion,
  SuggestionEntry,
  SuggestionKind,
  TextPage,
  TextSummary,
} from "./types";
import type { DocumentsCore } from "./documents";
import type { ProfileCore } from "./profile";
import type { VaultCore } from "./vault";
import type { VoiceCore } from "./voice";

/** Everything the interface can ask for. It sends IDs and typed text, never a path to act on. */
export type AboutCore = {
  getAbout(): Promise<{ version: string; licences: boolean }>;
  readLicences(): Promise<string>;
  /** Asks GitHub. `pressed` is false when nobody pressed anything, which needs the setting. */
  checkForUpdate(pressed: boolean): Promise<{ newer: string | null }>;
  openReleases(): Promise<void>;
};

export type Core = AboutCore & DocumentsCore & ProfileCore & VaultCore & VoiceCore & {
  /** Questions and answers of earlier days. None when the person does not keep them. */
  getTalks(): Promise<readonly KeptTalk[]>;
  saveTalks(talks: readonly KeptTalk[]): Promise<void>;
  /** Opens the system's folder picker, where several can be selected. Null when cancelled. */
  addRoots(): Promise<AddedRoots | null>;
  listRoots(): Promise<Root[]>;
  removeRoot(rootId: number): Promise<void>;
  listExclusions(): Promise<Exclusion[]>;
  addExclusion(rootId: number | null, kind: ExclusionKind, pattern: string): Promise<Exclusion>;
  removeExclusion(exclusionId: number): Promise<void>;
  startScan(rootId: number): Promise<ScanJob>;
  pauseScan(jobId: number): Promise<ScanJob>;
  resumeScan(jobId: number): Promise<ScanJob>;
  cancelScan(jobId: number): Promise<ScanJob>;
  listScanJobs(cursor?: string): Promise<Page<ScanJob>>;
  listScanErrors(jobId: number, cursor?: string): Promise<Page<ScanError>>;
  searchFiles(query: SearchQuery): Promise<Page<FileRow>>;
  countFiles(query: SearchQuery): Promise<number>;
  /** Files with nearly this name, for a search that found nothing. */
  closeNames(query: SearchQuery): Promise<FileRow[]>;
  listSavedSearches(): Promise<SavedSearch[]>;
  saveSearch(name: string, search: SavedChoices): Promise<number>;
  renameSavedSearch(searchId: number, name: string): Promise<void>;
  deleteSavedSearch(searchId: number): Promise<void>;
  listGroups(): Promise<FileGroup[]>;
  listGroupFiles(groupId: number, cursor?: string): Promise<Page<GroupFile>>;
  addGroup(kind: GroupKind, name: string): Promise<number>;
  renameGroup(groupId: number, name: string): Promise<void>;
  /** Deletes the tag or collection, never a file. */
  deleteGroup(groupId: number): Promise<void>;
  /** Puts a file in exactly these groups, and in tags with these names, which are made if needed. An empty note removes it. */
  setFileGroups(fileId: number, groupIds: number[], newTags: string[], note: string): Promise<void>;
  setBookmark(fileId: number, on: boolean): Promise<void>;
  takeOutOfGroup(groupId: number, fileId: number): Promise<void>;
  getFile(fileId: number): Promise<FileDetails>;
  openFile(fileId: number): Promise<void>;
  revealFile(fileId: number): Promise<void>;
  /** Whether this system has a share panel. */
  canShare(): Promise<boolean>;
  /** Opens the share panel of the system. The person chooses there where the text goes. */
  shareText(text: string): Promise<void>;
  listSimilar(cursor?: string): Promise<Page<SimilarGroup>>;
  compareFiles(fileId: number, otherId: number, options: CompareOptions): Promise<Comparison>;
  /** Looks at the disk, so a page can be short and still have a next one. */
  listEmptyFolders(cursor?: string): Promise<Page<EmptyFolder>>;
  revealFolder(folderId: number): Promise<void>;
  getSettings(): Promise<Settings>;
  setSetting(key: string, value: string): Promise<Settings>;
  /** Rust opens the system's dialogs, so no path comes here. False or null means cancelled. */
  exportSettings(withRules: boolean): Promise<boolean>;
  chooseImport(): Promise<ImportPreview | null>;
  applyImport(importId: number, allowWeaker: boolean): Promise<Settings>;
  resetSettings(): Promise<Settings>;
  /** Copies of the settings on this PC, the newest first. */
  listSettingsBackups(): Promise<readonly SettingsBackup[]>;
  /** False when nothing has changed since the last copy. */
  backUpSettings(): Promise<boolean>;
  /** What going back to a copy would change. `applyImport` does it. */
  readSettingsBackup(atMs: number): Promise<ImportPreview>;
  getSettingsText(): Promise<string>;
  /** What the text would change. `applyImport` does it. */
  readSettingsText(text: string): Promise<ImportPreview>;
  /** A JPEG of a photo or of the first page of a PDF. Empty when there is none. */
  getSmallPicture(fileId: number, side: number): Promise<ArrayBuffer>;
  getPrivacyStatus(): Promise<PrivacyStatus>;
  resetIndex(): Promise<void>;
  /** Works only while the index is damaged. */
  rebuildIndex(): Promise<RebuildResult>;
  getStorageSummary(): Promise<StorageSummary>;
  getFileDates(): Promise<FileDates>;
  findDuplicates(): Promise<ScanJob>;
  getDuplicateSummary(): Promise<DuplicateSummary>;
  listDuplicateGroups(cursor?: string): Promise<Page<DuplicateGroup>>;
  listCopies(fileId: number, cursor?: string): Promise<Page<CopyRow>>;
  /** The usual extension of what the contents are, when the name says something else. */
  getUnexpectedType(fileId: number): Promise<string | null>;
  /** One result for each place inside a document. */
  searchContents(query: SearchQuery): Promise<Page<ContentHit>>;
  /** Null when this version does not read documents. */
  getTextSummary(): Promise<TextSummary | null>;
  getHardware(): Promise<Hardware>;
  /** Text around `at`, or from the beginning. `text` is what to mark in it. */
  readText(fileId: number, text: string, at: number | undefined, backwards: boolean): Promise<TextPage>;
  readDocuments(): Promise<ScanJob>;
  /** What one folder inside an archive holds. `folder` only chooses what to show. */
  listArchive(fileId: number, folder: string, cursor?: string): Promise<ArchivePage>;
  /** Null when this version cannot move files; the interface then shows nothing about it. */
  listLooseFolders(): Promise<LooseFolder[] | null>;
  /** Changes nothing. */
  planMoves(folderId: number, by: SortBy): Promise<MovePlan>;
  /** Moves the files with these numbers and no others. */
  approveMoves(planId: number, numbers: number[]): Promise<ScanJob>;
  undoChange(changeId: number): Promise<ScanJob>;
  listChanges(cursor?: string): Promise<Page<Change>>;
  listChangeItems(changeId: number, cursor?: string): Promise<Page<ChangeItem>>;
  /** Null when this version comes without AI; the interface then shows nothing about it. */
  getAiStatus(): Promise<AiStatus | null>;
  /** Rust opens the system's file picker. Null means cancelled. Copies nothing. */
  chooseModel(): Promise<ChosenModel | null>;
  /** Copies the chosen file in the background; `getAiStatus` says how far it is. */
  addModel(chosenId: number): Promise<void>;
  /** Stops one of them. What a download has so far is kept. */
  cancelAddingModel(modelId: string): Promise<void>;
  /** Uses the network. Downloads one model of the list in the background, or goes on with it. Several can run at once. */
  downloadModel(modelId: string): Promise<void>;
  discardDownload(modelId: string): Promise<void>;
  /** Deletes Neofile's own copy, never the file it came from. */
  removeModel(modelId: string): Promise<void>;
  /** Null when this version cannot search by meaning. */
  getMeaningSummary(): Promise<MeaningSummary | null>;
  prepareMeaning(): Promise<ScanJob>;
  /** Places in documents that are close in meaning, the closest first. */
  searchMeaning(query: SearchQuery): Promise<Page<ContentHit>>;
  /** Starts on a question and forgets the one before. `getQuestion` has the answer later. */
  /** In one approved folder, or in all of them. */
  /** `fileId`: about this file alone. `plain`: it was read as a request before, and is a question after all. */
  askQuestion(question: string, rootId: number | null, fileId?: number | null, plain?: boolean): Promise<Question>;
  getQuestion(): Promise<Question | null>;
  dropQuestion(): Promise<void>;
  /** Starts and forgets the work before. `getAiWork` has the result later. */
  startAiWork(task: AiTask): Promise<AiWork>;
  getAiWork(): Promise<AiWork | null>;
  dropAiWork(): Promise<void>;
  renameSuggestedFolder(workId: number, folder: number, name: string): Promise<AiWork>;
  /** The plan for a new name, approved with `approveMoves`. */
  planRename(fileId: number, name: string): Promise<MovePlan>;
  getSpaceMap(level: SpaceLevel, skip?: number): Promise<SpaceMap>;
  getStorageHistory(): Promise<StorageHistory>;
  /** Deletes the measurements, never a file of the person's. */
  deleteStorageHistory(): Promise<void>;
  listSuggestions(): Promise<Suggestion[]>;
  listSuggestionItems(suggestion: SuggestionKind, cursor?: string): Promise<Page<SuggestionEntry>>;
  /** Rust opens the system's dialog. False means cancelled there or with `cancelExport`. */
  exportData(choices: ExportChoices): Promise<boolean>;
  cancelExport(): Promise<void>;
  /** How many letters a PDF shows as boxes, because its fonts do not have them. `null` means cancelled. */
  exportReport(groupId: number, files: boolean, notes: boolean, format: ReportFormat): Promise<number | null>;
  getAutomaticStatus(): Promise<AutomaticStatus>;
  /** `null` pauses until `resumeAutomatic`. */
  pauseAutomatic(minutes: number | null): Promise<void>;
  resumeAutomatic(): Promise<void>;
  getRecentFiles(): Promise<RecentFiles>;
  forgetOpenedFiles(): Promise<void>;
  listPrivateFolders(): Promise<PrivateFolder[]>;
  /** Opens the system's folder picker. False when the person cancelled. */
  addPrivateFolder(): Promise<boolean>;
  removePrivateFolder(folderId: number): Promise<void>;
  setWatched(rootId: number, on: boolean): Promise<Root>;
  /** Where files with this in their name were, and where they may be now. */
  findFormerPlaces(text: string): Promise<FormerPlace[]>;
  /** Null when this version cannot move files. */
  listRules(): Promise<FileRules | null>;
  listRuleFolders(): Promise<RuleFolder[]>;
  /** A new or changed rule is off. Returns its ID. */
  saveRule(ruleId: number | null, choices: RuleChoices): Promise<number>;
  deleteRule(ruleId: number): Promise<void>;
  /** Changes nothing. */
  previewRule(choices: RuleChoices): Promise<RulePreview>;
  cancelRulePreview(): Promise<void>;
  /** Needs a complete preview of exactly this rule. */
  turnRuleOn(ruleId: number, previewId: number): Promise<void>;
  turnRuleOff(ruleId: number): Promise<void>;
  /** For new files in one approved folder. Changes nothing. */
  getRuleSuggestions(rootId: number): Promise<RuleSuggestions>;
  /** The rules speak of these files again only when they change. */
  dismissRuleFiles(fileIds: number[]): Promise<void>;
};

/** The one place in the interface that calls Tauri. */
export const tauriCore: Core = {
  addRoots: () => invoke("add_roots"),
  listRoots: () => invoke("list_roots"),
  removeRoot: (rootId) => invoke("remove_root", { rootId }),
  listExclusions: () => invoke("list_exclusions"),
  addExclusion: (rootId, kind, pattern) => invoke("add_exclusion", { rootId, kind, pattern }),
  removeExclusion: (exclusionId) => invoke("remove_exclusion", { exclusionId }),
  startScan: (rootId) => invoke("start_scan", { rootId }),
  pauseScan: (jobId) => invoke("pause_scan", { jobId }),
  resumeScan: (jobId) => invoke("resume_scan", { jobId }),
  cancelScan: (jobId) => invoke("cancel_scan", { jobId }),
  listScanJobs: (cursor) => invoke("list_scan_jobs", { cursor }),
  listScanErrors: (jobId, cursor) => invoke("list_scan_errors", { jobId, cursor }),
  searchFiles: (query) => invoke("search_files", { query }),
  closeNames: (query) => invoke("close_names", { query }),
  countFiles: (query) => invoke("count_files", { query }),
  listSavedSearches: () => invoke("list_saved_searches"),
  saveSearch: (name, search) => invoke("save_search", { name, search }),
  renameSavedSearch: (searchId, name) => invoke("rename_saved_search", { searchId, name }),
  deleteSavedSearch: (searchId) => invoke("delete_saved_search", { searchId }),
  listGroups: () => invoke("list_groups"),
  listGroupFiles: (groupId, cursor) => invoke("list_group_files", { groupId, cursor }),
  addGroup: (kind, name) => invoke("add_group", { kind, name }),
  renameGroup: (groupId, name) => invoke("rename_group", { groupId, name }),
  deleteGroup: (groupId) => invoke("delete_group", { groupId }),
  setFileGroups: (fileId, groupIds, newTags, note) => invoke("set_file_groups", { fileId, groupIds, newTags, note }),
  setBookmark: (fileId, on) => invoke("set_bookmark", { fileId, on }),
  takeOutOfGroup: (groupId, fileId) => invoke("take_out_of_group", { groupId, fileId }),
  getFile: (fileId) => invoke("get_file", { fileId }),
  openFile: (fileId) => invoke("open_file", { fileId }),
  revealFile: (fileId) => invoke("reveal_file", { fileId }),
  canShare: () => invoke("can_share"),
  shareText: (text) => invoke("share_text", { text }),
  listSimilar: (cursor) => invoke("list_similar", { cursor }),
  compareFiles: (fileId, otherId, options) => invoke("compare_files", { fileId, otherId, options }),
  listEmptyFolders: (cursor) => invoke("list_empty_folders", { cursor }),
  revealFolder: (folderId) => invoke("reveal_folder", { folderId }),
  getSettings: () => invoke("get_settings"),
  setSetting: (key, value) => invoke("set_setting", { key, value }),
  exportSettings: (withRules) => invoke("export_settings", { withRules }),
  chooseImport: () => invoke("choose_import"),
  applyImport: (importId, allowWeaker) => invoke("apply_import", { importId, allowWeaker }),
  resetSettings: () => invoke("reset_settings", { confirm: true }),
  listSettingsBackups: () => invoke("list_settings_backups"),
  backUpSettings: () => invoke("back_up_settings"),
  readSettingsBackup: (atMs) => invoke("read_settings_backup", { atMs }),
  getSettingsText: () => invoke("get_settings_text"),
  readSettingsText: (text) => invoke("read_settings_text", { text }),
  getSmallPicture: (fileId, side) => invoke("get_small_picture", { fileId, side }),
  getPrivacyStatus: () => invoke("get_privacy_status"),
  resetIndex: () => invoke("reset_index", { confirm: true }),
  rebuildIndex: () => invoke("rebuild_index", { confirm: true }),
  getStorageSummary: () => invoke("get_storage_summary"),
  getFileDates: () => invoke("get_file_dates"),
  findDuplicates: () => invoke("find_duplicates"),
  getDuplicateSummary: () => invoke("get_duplicate_summary"),
  listDuplicateGroups: (cursor) => invoke("list_duplicate_groups", { cursor }),
  listCopies: (fileId, cursor) => invoke("list_copies", { fileId, cursor }),
  getUnexpectedType: (fileId) => invoke("get_unexpected_type", { fileId }),
  searchContents: (query) => invoke("search_contents", { query }),
  getTextSummary: () => invoke("get_text_summary"),
  readText: (fileId, text, at, backwards) => invoke("read_text", { fileId, text, at, backwards }),
  readDocuments: () => invoke("read_documents"),
  listArchive: (fileId, folder, cursor) => invoke("list_archive", { fileId, folder, cursor }),
  listLooseFolders: () => invoke("list_loose_folders"),
  planMoves: (folderId, by) => invoke("plan_moves", { folderId, by }),
  approveMoves: (planId, numbers) => invoke("approve_moves", { planId, numbers }),
  undoChange: (changeId) => invoke("undo_change", { changeId }),
  listChanges: (cursor) => invoke("list_changes", { cursor }),
  listChangeItems: (changeId, cursor) => invoke("list_change_items", { changeId, cursor }),
  getHardware: () => invoke("get_hardware"),
  getAiStatus: () => invoke("get_ai_status"),
  chooseModel: () => invoke("choose_model"),
  addModel: (chosenId) => invoke("add_model", { chosenId }),
  cancelAddingModel: (modelId) => invoke("cancel_adding_model", { modelId }),
  downloadModel: (modelId) => invoke("download_model", { modelId }),
  discardDownload: (modelId) => invoke("discard_download", { modelId }),
  removeModel: (modelId) => invoke("remove_model", { modelId, confirm: true }),
  getMeaningSummary: () => invoke("get_meaning_summary"),
  prepareMeaning: () => invoke("prepare_meaning"),
  searchMeaning: (query) => invoke("search_meaning", { query }),
  askQuestion: (question, rootId, fileId = null, plain = false) => invoke("ask_question", { question, rootId, fileId, plain }),
  getQuestion: () => invoke("get_question"),
  dropQuestion: () => invoke("drop_question"),
  startAiWork: (task) => invoke("start_ai_work", { task }),
  getAiWork: () => invoke("get_ai_work"),
  dropAiWork: () => invoke("drop_ai_work"),
  renameSuggestedFolder: (workId, folder, name) => invoke("rename_suggested_folder", { workId, folder, name }),
  planRename: (fileId, name) => invoke("plan_rename", { fileId, name }),
  getSpaceMap: (level, skip) => invoke("get_space_map", { level, skip }),
  getStorageHistory: () => invoke("get_storage_history"),
  deleteStorageHistory: () => invoke("delete_storage_history", { confirm: true }),
  listSuggestions: () => invoke("list_suggestions"),
  listSuggestionItems: (suggestion, cursor) => invoke("list_suggestion_items", { suggestion, cursor }),
  exportData: (choices) => invoke("export_data", { choices }),
  cancelExport: () => invoke("cancel_export"),
  exportReport: (groupId, files, notes, format) => invoke("export_report", { groupId, files, notes, format }),
  getAutomaticStatus: () => invoke("get_automatic_status"),
  pauseAutomatic: (minutes) => invoke("pause_automatic", { minutes }),
  resumeAutomatic: () => invoke("resume_automatic"),
  getRecentFiles: () => invoke("get_recent_files"),
  forgetOpenedFiles: () => invoke("forget_opened_files"),
  listPrivateFolders: () => invoke("list_private_folders"),
  addPrivateFolder: () => invoke("add_private_folder"),
  removePrivateFolder: (folderId) => invoke("remove_private_folder", { folderId }),
  setWatched: (rootId, on) => invoke("set_watched", { rootId, on }),
  findFormerPlaces: (text) => invoke("find_former_places", { text }),
  listRules: () => invoke("list_rules"),
  listRuleFolders: () => invoke("list_rule_folders"),
  saveRule: (ruleId, choices) => invoke("save_rule", { ruleId, choices }),
  deleteRule: (ruleId) => invoke("delete_rule", { ruleId }),
  previewRule: (choices) => invoke("preview_rule", { choices }),
  cancelRulePreview: () => invoke("cancel_rule_preview"),
  turnRuleOn: (ruleId, previewId) => invoke("turn_rule_on", { ruleId, previewId }),
  turnRuleOff: (ruleId) => invoke("turn_rule_off", { ruleId }),
  getRuleSuggestions: (rootId) => invoke("get_rule_suggestions", { rootId }),
  dismissRuleFiles: (fileIds) => invoke("dismiss_rule_files", { fileIds }),
  listTables: (fileId) => invoke("list_tables", { fileId }),
  exportTable: (fileId, number) => invoke("export_table", { fileId, number }),
  planExtract: (fileId, chosen) => invoke("plan_extract", { fileId, chosen }),
  approveExtract: (planId) => invoke("approve_extract", { planId }),
  cancelExtract: () => invoke("cancel_extract"),
  getExtractProgress: () => invoke("get_extract_progress"),
  revealExtracted: () => invoke("reveal_extracted"),
  knowledgeGraph: (middle) => invoke("knowledge_graph", { middle }),
  codeMap: () => invoke("code_map"),
  codeConfigs: (project) => invoke("code_configs", { project }),
  searchCode: (text, what, project, cursor) => invoke("search_code", { text, what, project, cursor }),
  knowledgeEntities: (kind) => invoke("knowledge_entities", { kind }),
  knowledgeEntity: (kind, key) => invoke("knowledge_entity", { kind, key }),
  knowledgeTimeline: (all) => invoke("knowledge_timeline", { all }),
  knowledgeDeadlines: () => invoke("knowledge_deadlines"),
  correctDate: (fileId, key, day, clear) => invoke("correct_date", { fileId, key, day, clear }),
  setReminder: (fileId, key, daysBefore) => invoke("set_reminder", { fileId, key, daysBefore }),
  checkDocuments: (items) => invoke("check_documents", { items }),
  getFileFacts: (fileId) => invoke("get_file_facts", { fileId }),
  listVersions: (cursor) => invoke("list_versions", { cursor }),
  setVersionsApart: (fileId, others, apart) => invoke("set_versions_apart", { fileId, others, apart }),
  getLock: () => invoke("get_lock"),
  unlockApp: (kind, secret) => invoke("unlock_app", { kind, secret }),
  lockApp: () => invoke("lock_app"),
  unlockWithHello: () => invoke("unlock_with_hello"),
  setAppPassword: (old, password) => invoke("set_app_password", { old, password }),
  removeAppPassword: (kind, secret) => invoke("remove_app_password", { kind, secret }),
  getHello: () => invoke("get_hello"),
  setHello: (on) => invoke("set_hello", { on }),
  getTalks: () => invoke("get_talks"),
  saveTalks: (talks) => invoke("save_talks", { talks }),
  getProfile: () => invoke("get_profile"),
  saveProfile: ({ name, birthDate, picture }) => invoke("save_profile", { name, birthDate, picture }),
  finishSetup: () => invoke("finish_setup"),
  choosePicture: () => invoke("choose_picture"),
  stillHere: () => invoke("still_here"),
  getVault: () => invoke("get_vault"),
  createVault: (password) => invoke("create_vault", { password }),
  chooseVault: () => invoke("choose_vault"),
  forgetVault: () => invoke("forget_vault"),
  confirmRecovery: (key) => invoke("confirm_recovery", { key }),
  unlockVault: (kind, secret) => invoke("unlock_vault", { kind, secret }),
  lockVault: () => invoke("lock_vault"),
  setVaultIdle: (minutes) => invoke("set_vault_idle", { minutes }),
  changeVaultPassword: (kind, secret, password) => invoke("change_vault_password", { kind, secret, password }),
  newRecoveryKey: (password) => invoke("new_recovery_key", { password }),
  addToVault: (fileIds) => invoke("add_to_vault", { fileIds }),
  cancelVaultWork: () => invoke("cancel_vault_work"),
  removeOriginal: (itemId, fileId) => invoke("remove_original", { itemId, fileId, confirm: true }),
  readVaultText: (itemId) => invoke("read_vault_text", { itemId }),
  saveVaultCopy: (itemId) => invoke("save_vault_copy", { itemId }),
  removeFromVault: (itemId) => invoke("remove_from_vault", { itemId, confirm: true }),
  getVoice: () => invoke("get_voice"),
  getDevices: () => invoke("get_devices"),
  startListening: () => invoke("start_listening"),
  voiceLevel: () => invoke("voice_level"),
  hearSoFar: () => invoke("hear_so_far"),
  finishListening: () => invoke("finish_listening"),
  stopVoice: () => invoke("stop_voice"),
  readAloud: (text) => invoke("read_aloud", { text }),
  downloadVoiceModel: (modelId) => invoke("download_voice_model", { modelId }),
  cancelVoiceDownload: (modelId) => invoke("cancel_voice_download", { modelId }),
  removeVoiceModel: (modelId) => invoke("remove_voice_model", { modelId, confirm: true }),
  transcribeFile: (fileId, language) => invoke("transcribe_file", { fileId, language }),
  getTranscribing: () => invoke("get_transcribing"),
  cancelTranscript: (fileId) => invoke("cancel_transcript", { fileId }),
  getAbout: () => invoke("get_about"),
  readLicences: () => invoke("read_licences"),
  checkForUpdate: (pressed) => invoke("check_for_update", { pressed }),
  openReleases: () => invoke("open_releases"),
};

/** In a plain browser there is no window to ask, and nothing happens. */
async function onWindow<T>(act: (window: Window) => Promise<T>): Promise<T | undefined> {
  try {
    return await act(getCurrentWindow());
  } catch {
    return undefined;
  }
}

/** What the title bar needs. On Windows the app draws it itself; Linux keeps the one of the desktop. */
export const appWindow = {
  drawsTitleBar: (): boolean => isTauri() && navigator.userAgent.includes("Windows"),
  isMaximized: async (): Promise<boolean> => (await onWindow((window) => window.isMaximized())) === true,
  minimize: () => void onWindow((window) => window.minimize()),
  toggleMaximize: () => void onWindow((window) => window.toggleMaximize()),
  close: () => void onWindow((window) => window.close()),
};

/** Commands fail with an `AppError`. Anything else is a fault in Neofile and gets a plain sentence. */
export function toAppError(problem: unknown): AppError {
  if (typeof problem === "object" && problem !== null && "code" in problem && "message" in problem) {
    const { code, message } = problem;
    if (typeof code === "string" && typeof message === "string") return problem as AppError;
  }
  return {
    code: "INTERNAL",
    message: "Something went wrong inside Neofile. Your files are not affected. Try again.",
  };
}
