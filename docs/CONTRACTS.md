# Contract between the interface and the core

Every command here is built. The Rust types in
`crates/core/src/types.rs` are the source. `ui/src/bridge/types.ts` is written by hand to match, so
change both together: a generator would be a dependency for about fifteen small types. IDs are integers and times are Unix milliseconds in this
contract. The database stores nanoseconds, which are too large to be exact in JavaScript.

## Commands

| Command | Input | Returns | Notes |
|---|---|---|---|
| `add_roots` | none | `AddedRoots` or `null` | Rust opens the system folder picker, where several folders can be selected. `null` means cancelled. A folder inside, or around, one already listed is refused, and the others are still added |
| `list_roots` | none | `Root[]` | |
| `remove_root` | `rootId` | nothing | Removes index entries only. Refused during a scan. Confirm in the interface |
| `list_exclusions` | none | `Exclusion[]` | |
| `add_exclusion` | `rootId` or `null`, `kind`, `pattern` | `Exclusion` | Returns the new rule. `null` applies everywhere. A rule that is already there is refused. Takes effect at the next scan |
| `remove_exclusion` | `exclusionId` | nothing | The files come back at the next scan |
| `start_scan` | `rootId` | `ScanJob` | Returns at once. Joins the queue. Asking again while the folder's scan waits or runs returns that job |
| `pause_scan`, `resume_scan`, `cancel_scan` | `jobId` | `ScanJob` | Safe to call twice. A job that waits can be cancelled, not paused |
| `list_scan_jobs` | `cursor?` | `Page<ScanJob>` | Newest first. A running job carries live numbers |
| `list_scan_errors` | `jobId`, `cursor?` | `Page<ScanError>` | |
| `search_files` | `SearchQuery` | `Page<FileRow>` | 100 rows a page by default, 500 at most. `group` puts files of one type, date or folder together; `matchCase` and `wholeWords` are about names |
| `get_file` | `fileId` | `FileDetails` | From the index; the disk is not touched. `copies` counts the other files known to have the same contents |
| `get_unexpected_type` | `fileId` | text or `null` | Reads the first 8 KiB of the file, after the same checks as `open_file`. Returns the usual extension of what the contents are when the name says something else. `null` when they agree, when it is not known, and for a cloud-only file, which is not read |
| `open_file` | `fileId` | nothing | Checks the disk again first. `NOT_OPENABLE` for programs, scripts and unclear types; `NOT_ALLOWED` for a cloud-only file or when something else is in its place |
| `reveal_file` | `fileId` | nothing | The same checks, but for every type. Selects the file in Explorer; on Linux it only opens the folder |
| `can_share` | none | boolean | Whether the system has a share panel. Only Windows |
| `share_text` | `text` | nothing | Opens the share panel of Windows for a text of the chat. Not while Neofile is locked, and at most 100,000 bytes. What the person does there is not known |
| `list_similar` | `cursor` | `Page<SimilarGroup>` | From the text in the index; needs "Search inside documents". Took 2.1 s for 50,000 documents on the test PC, without holding the index |
| `compare_files` | `fileId`, `otherId` | `Comparison` | Text only. `NOT_FOUND` when the text of one is not in the index. At most 2,000 rows |
| `list_empty_folders` | `cursor` | `Page<EmptyFolder>` | Looks at the disk, for about 2 seconds at most, so a page can be short and still have a next one. A folder counts only when nothing at all is in it |
| `reveal_folder` | `folderId` | nothing | Checked on the disk like a file |
| `get_settings`, `set_setting` | known key and value | `Settings` | Keys and choices are listed in [SETTINGS.md](SETTINGS.md). Unknown keys and values are refused |
| `export_settings` | `withRules` | `true`, or `false` when cancelled | Rust opens the system's save dialog, which asks before a file is replaced. Only a `.json` file outside Neofile's own folder. Approved folders are never in the file; skip rules that apply everywhere are, only when `withRules` is true |
| `choose_import` | none | `ImportPreview` or `null` | Rust opens the system's dialog and reads at most 256 KiB. Every part is checked, and one wrong part refuses the whole file. Changes nothing |
| `apply_import` | `importId`, `allowWeaker` | `Settings` | All in one transaction. Works once for each preview. Never adds a folder and never removes a skip rule. Changes marked `weaker` are left out unless `allowWeaker` is true |
| `reset_settings` | `confirm: true` | `Settings` | Every choice goes back to its default. Folders, skip rules and the index stay |
| `list_settings_backups` | none | `SettingsBackup[]` | Copies of the settings on this PC, newest first |
| `back_up_settings` | none | boolean | `false` when nothing changed since the last copy. The last 10 are kept |
| `read_settings_backup` | `atMs` | `ImportPreview` | What going back to that copy would change. `apply_import` does it |
| `get_settings_text` | none | text | What `export_settings` would write, without skip rules |
| `read_settings_text` | `text` | `ImportPreview` | The same checks as for a chosen file. Changes nothing |
| `get_small_picture` | `fileId`, `side` | bytes | A JPEG of a photo or of the first page of a PDF, drawn in a process of its own. Empty when there is none. Not stored. A cloud-only file is not read |
| `get_talks`, `save_talks` | none; `KeptTalk[]` | `KeptTalk[]`; nothing | Questions and answers of earlier days. Empty, and nothing is stored, unless the person keeps them |
| `get_privacy_status` | none | `PrivacyStatus` | Storage paths, index size, network features, encryption |
| `get_hardware` | none | `ThisPc` | Memory, processor, graphics and the disk with the index, asked anew each time. `null` for what the system did not say. Not stored or logged |
| `reset_index` | `confirm: true` | nothing | Deletes the index, never user files. Stops a running scan first |
| `get_storage_summary` | none | `StorageSummary` | File sizes added up, not space on the disk. A folder inside another chosen folder is counted once |
| `get_file_dates` | none | `FileDates` | How many files were last changed on each of the past 30 days, and how old all files are. Days begin at midnight on this PC |
| `find_duplicates` | none | `ScanJob` | Returns at once. Covers every folder. Joins the queue like a scan. `NOT_FOUND` when there is no folder. Pausing, resuming and cancelling use the scan commands |
| `get_duplicate_summary` | none | `DuplicateSummary` | What the last check found |
| `list_duplicate_groups` | `cursor?` | `Page<DuplicateGroup>` | Most extra space first |
| `list_copies` | `fileId`, `cursor?` | `Page<CopyRow>` | The files with the same contents as this one, itself included |
| `search_contents` | `SearchQuery` | `Page<ContentHit>` | One row for each place inside a document, best match first; `sort` and `descending` do not apply. Words may stand anywhere in the same passage, a "phrase in quotation marks" must match as it is, and the last word may be unfinished from three letters on |
| `get_text_summary` | none | `TextSummary` or `null` | `null` when the programs that read documents are not there. The interface then shows nothing about document text |
| `read_text` | `fileId`, `text`, `at?`, `backwards` | `TextPage` | The stored text from the passage `at` on, or before it, with matches of `text` marked. The file is not opened |
| `close_names` | `SearchQuery` | `FileRow[]` | Files with nearly this name, the best first: spoken ("06 tables dot md"), misspelt or written in another way. Reads every name, so only for a search that found nothing |
| `count_files` | `SearchQuery` | number | How many files `search_files` would find |
| `list_saved_searches` | none | `SavedSearch[]` | By name |
| `save_search` | `name`, `SavedChoices` | number | The new ID. `INVALID_INPUT` when the name is taken or empty |
| `rename_saved_search` | `searchId`, `name` | nothing | |
| `delete_saved_search` | `searchId` | nothing | Only the entry in the list; no file is touched |
| `list_groups` | none | `FileGroup[]` | Tags and collections, by name. First come `bookmarks` and `notes`, once there are any |
| `list_group_files` | `groupId`, `cursor` | `Page<GroupFile>` | By name; 100 a page |
| `add_group` | `kind`, `name` | number | The new ID. `INVALID_INPUT` when the name is taken or empty |
| `rename_group` | `groupId`, `name` | nothing | |
| `delete_group` | `groupId` | nothing | Only the group; no file is touched |
| `set_file_groups` | `fileId`, `groupIds`, `newTags`, `note` | nothing | All or nothing. The file is then in exactly these groups. Tags in `newTags` are made if needed. An empty `note` removes the note; at most 10,000 characters |
| `set_bookmark` | `fileId`, `on` | nothing | |
| `take_out_of_group` | `groupId`, `fileId` | nothing | |
| `list_archive` | `fileId`, `folder`, `cursor?` | `ArchivePage` | What one folder inside a ZIP or RAR holds, folders first. Read by the separate document process from the ZIP's own list; nothing is unpacked or stored. `folder` is a place inside the ZIP and is only compared with names, never used as a path. `problem` says why a ZIP was refused. Other files give `INVALID_INPUT` |
| `read_documents` | none | `ScanJob` | Reads new and changed documents. Also happens by itself after a scan. Refused while `search.contents` is off |
| `list_loose_folders` | none | `LooseFolder[]` or `null` | Folders with two or more files of their own, at most 200. `null` when this version cannot move files; the interface then shows nothing about it, and the next five commands are refused |
| `plan_moves` | `folderId`, `by` | `MovePlan` | Changes nothing. At most 1,000 files. Only the last plan can be approved |
| `approve_moves` | `planId`, `numbers` | `ScanJob` | Moves the files with these numbers and no others. Works once for each plan. A scan of the folder follows by itself |
| `undo_change` | `changeId` | `ScanJob` | Moves files back, unless the old name is taken by now |
| `list_changes` | `cursor?` | `Page<Change>` | Every change, newest first, 50 at a time. Finds out first how far a stopped move got |
| `list_change_items` | `changeId`, `cursor?` | `Page<ChangeItem>` | Every file of a change, and why one was not moved |
| `rebuild_index` | `confirm: true` | `RebuildResult` | Only for a damaged index; refused otherwise. Keeps the folders, skip rules and settings that can be read. The file list is not kept, so the folders must be scanned again |
| `get_ai_status` | none | `AiStatus` or `null` | `null` when this version comes without the programs for AI; the interface then shows nothing about it, and the next twelve commands are refused |
| `choose_model` | none | `ChosenModel` or `null` | Rust opens the system's file picker. Copies nothing yet. A file whose size is not that of a model on the list is refused |
| `add_model` | `chosenId` | nothing | Returns at once and copies in the background, checking the SHA-256. `get_ai_status` lists under `adding` how far each one is, and under `problems` why a file was refused |
| `download_model` | `modelId` | nothing | Uses the network. Only for a model on the list, from its fixed address. Returns at once; goes on with a stopped download. Checked like an added file, and deleted if it does not match. Several can run at once, each model only once; they are checked one after the other |
| `discard_download` | `modelId` | nothing | Deletes what a stopped download left |
| `cancel_adding_model` | `modelId` | nothing | Stops that one only. Also pauses a download; what arrived is kept |
| `remove_model` | `modelId`, `confirm: true` | nothing | Deletes Neofile's own copy, never the file it came from |
| `get_meaning_summary` | none | `MeaningSummary` or `null` | How many documents can be found by meaning |
| `prepare_meaning` | none | `ScanJob` | Makes the vectors for new and changed documents. Also happens by itself after documents were read. Needs `search.meaning` and a search model |
| `search_meaning` | `SearchQuery` | `Page<ContentHit>` | The closest places first, one page only. Passages below a likeness of 0.33, or of 0.85 of the best one, are left out, and the same text is listed once. The filters work as in `search_contents` |
| `ask_question` | `question`, `rootId?`, `fileId?`, `plain?` | `Question` | In one approved folder, in all, or about the one file that the person chose. If it is something to do, `act` says what (`change`, `open`, `show`, `summarise`) and nothing is looked up; `plain` skips the check for a change. Looking for a file by name gives `files` to choose from. Returns at once and forgets the question before. `NOT_ALLOWED` while `assistant.on` is off |
| `get_question` | none | `Question` or `null` | The last question and how far it is. An answer is in it only after `answer-check` supported every statement |
| `drop_question` | none | nothing | Stops the work on it and forgets it |
| `knowledge_graph` | `middle: GraphPoint` | `GraphView` | What is around a file, name, date, tag or collection, in two steps and at most 18 boxes. Every connection has its line, or is a tag or collection. Empty when the middle is gone |
| `code_map` | none | `CodeMap` | Projects in the approved folders, from names in the index |
| `code_configs` | `project?` | `ConfigFile[]` | Settings files of one project, by its folder, or of all. At most 500 |
| `search_code` | `text`, `what`, `project?`, `cursor?` | `Page<CodeHit>` | Definitions or comments, 50 at a time |
| `get_lock` | none | `{ locked, on, hello, sharesPassword, who }` | Whether the window is locked, and the name and picture to show then. With `unlock_app` and `unlock_with_hello` the only command that works while locked; `main` refuses the others with `LOCKED` |
| `unlock_app` | `kind`, `secret` | none | `kind` is `password` or `recovery` |
| `lock_app` | none | none | Locks the vault too |
| `unlock_with_hello` | none | none | Windows asks for a face, a fingerprint or its PIN. Only when `set_hello` allowed it |
| `set_app_password` | `old: { kind, secret } \| null`, `password` | `string` | Turns the lock on or changes its password. Returns a new recovery key, once. `old` is needed while a lock is on. 8 letters or more |
| `remove_app_password` | `kind`, `secret` | none | Turns the lock off |
| `get_hello` | none | `"ready" \| "notSetUp" \| "none"` | What this PC can do. Always `none` on Linux |
| `set_hello` | `on` | none | Windows checks the person before it is switched on |
| `get_profile` | none | `Profile \| null` | `{ name, birthDate, picture, finished }`. Null before the first steps |
| `save_profile` | `name`, `birthDate`, `picture` | `Profile` | `picture` is `{ kind: "icon", name }`, `{ kind: "photo", jpeg }` (base64, at most 300,000 letters) or null |
| `finish_setup` | none | `Profile` | The first steps are not shown again. A skipped profile is saved with an empty name |
| `choose_picture` | none | bytes | Rust opens the file picker and returns a JPG, PNG or WebP of at most 25 MB, or nothing when cancelled. The window makes it small |
| `still_here` | none | none | Someone uses the window. At most every 20 seconds |
| `get_vault` | none | `VaultView` | State, files while it is open, and progress |
| `create_vault` | `password` | `string \| null` | Rust opens the folder picker. Returns the recovery key, once. Null when cancelled |
| `choose_vault` | none | `boolean` | Rust opens the folder picker for a vault made before |
| `forget_vault` | none | none | Forgets the place. Changes nothing in the vault |
| `confirm_recovery` | `key` | none | The person wrote the key down. No file goes in before |
| `unlock_vault`, `lock_vault` | `kind`, `secret`; none | none | Locking stops work on it |
| `set_vault_idle` | `minutes` | none | 0, 5, 10, 30 or 60. 0 is never |
| `change_vault_password` | `kind`, `secret`, `password` | none | Needs the old password or the recovery key |
| `new_recovery_key` | `password` | `string` | Ends the old one |
| `add_to_vault` | `fileIds` | `AddReport` | Encrypts and checks copies. At most 500. `cancel_vault_work` stops it |
| `remove_original` | `itemId`, `fileId`, `confirm` | none | Reads the copy once more, compares the original with it, deletes the original for good and forgets it in the index |
| `read_vault_text` | `itemId` | `{ text, cut }` | Plain text, the first 1 MiB, in memory only. `text` is null for other files |
| `save_vault_copy` | `itemId` | `string \| null` | Rust opens the folder picker. Not encrypted. Never replaces a file |
| `remove_from_vault` | `itemId`, `confirm` | none | Deletes the encrypted copy for good |
| `get_voice` | none | `VoiceStatus` or `null` | The speech models and the voices with their state, the downloads that run and any problems. Null in a build without voice |
| `start_listening` | none | none | Opens the microphone, for at most 60 seconds. Refused while voice is off or without a model |
| `voice_level` | none | 0 to 100 | How loud the microphone is now, to draw a wave. 0 when it is closed |
| `hear_so_far` | none | text | What was said up to now, to show it while the person speaks. The microphone stays open. Empty when there is nothing yet |
| `finish_listening` | none | `{ text, words }` | Closes the microphone and turns the sound into text. `words` is what to search for. Starts nothing by itself |
| `stop_voice` | none | none | Closes the microphone and drops the sound, or stops reading aloud |
| `read_aloud` | `text` | none | With the downloaded voice for its language, or else one of this PC. Only when that is switched on |
| `download_voice_model`, `cancel_voice_download`, `remove_voice_model` | `id`; `id`; `id` | none | IDs from the shipped list only. Several downloads can run at once |
| `transcribe_file` | `fileId`, `language` | none | Writes down what is said in a recording or video, one file after the other, at most 200 waiting. Needs the speech model of that language |
| `get_transcribing` | none | `Transcribing` or `null` | The file at work and how far it is, those that wait, and how the last ones ended |
| `cancel_transcript` | `fileId` | none | Stops it, or takes it out of the queue. An earlier transcript stays |
| `get_about` | none | `{ version, licences }` | `licences` is false in a build from source, which has no list |
| `read_licences` | none | `string` | The licences of all parts, at most 16 MiB |
| `check_for_update` | `pressed` | `{ newer: string \| null }` | Asks GitHub for the newest version. With `pressed` false it needs `privacy.updateCheck`. Downloads nothing |
| `open_releases` | none | none | Opens our page of versions in the browser. The address is fixed |
| `start_ai_work` | `AiTask` | `AiWork` | Other work for the model: suggest a name and tags, suggest folders, summarise, explain code, a request, a rule. Returns at once and forgets the work before. `NOT_ALLOWED` while `assistant.on` is off, and for suggestions also while `assistant.suggestChanges` is "never". A `request` may bring `aboutId`, the file that “it” means, and `fileIds` and `folderId`, what the person chose after the result `which` |
| `get_ai_work` | none | `AiWork` or `null` | How far it is, and its result. A result changes nothing |
| `drop_ai_work` | none | nothing | Stops it and forgets it |
| `rename_suggested_folder` | `workId`, `folder`, `name` | `AiWork` | Another name for a suggested folder, and a new plan |
| `plan_rename` | `fileId`, `name` | `Plan` | The plan for one new name. The type of the file must stay. Approved with `approve_moves` |
| `get_space_map` | `level` | `SpaceMap` | One level: every type, every folder, or inside one of them, the largest first. At most 30 boxes, the last one for the rest, with their places on a map of 220 by 100 |
| `get_storage_history` | none | `StorageHistory` | Only what was measured after scans that finished, from `history.db` |
| `delete_storage_history` | `confirm: true` | nothing | Deletes `history.db`, never user files |
| `list_suggestions` | none | `Suggestion[]` | Old downloads, extra copies, folders without changes, files without a copy, each with its reason. Changes nothing |
| `list_suggestion_items` | `suggestion`, `cursor?` | `Page<SuggestionEntry>` | What one suggestion is about, the largest first |
| `export_data` | `choices` | `boolean` | Rust opens the save dialog, so no path comes from the interface. A ZIP file with only the chosen parts, not encrypted. False when cancelled there or with `cancel_export`; then nothing is left behind. A file is replaced only if the dialog showed that it was there |
| `get_automatic_status` | none | `AutomaticStatus` | The schedule: the next scan, why it waits, and whether it is paused |
| `pause_automatic` | `minutes` or null | nothing | Null pauses until `resume_automatic`. A scan that the schedule started stops |
| `resume_automatic` | none | nothing | |
| `set_watched` | `rootId`, `on` | `Root` | Scans the folder soon after something in it changes, while the app is open. Pausing pauses this too |
| `find_former_places` | `text` | `FormerPlace[]` | Files whose name holds the text and that a scan found moved, renamed or gone. Without private folders |
| `list_rules`, `list_rule_folders` | none | `FileRules` or null, `RuleFolder[]` | Null without the organiser |
| `save_rule` | `ruleId` or null, `choices` | the rule's ID | A new or changed rule is off |
| `delete_rule`, `turn_rule_off` | `ruleId` | nothing | |
| `preview_rule`, `cancel_rule_preview` | `choices`, none | `RulePreview`, nothing | Tries the rule on the files that are there. Changes nothing |
| `turn_rule_on` | `ruleId`, `previewId` | nothing | Refused without a complete preview of exactly this rule |
| `get_rule_suggestions` | `rootId` | `RuleSuggestions` | New files that a rule matches. Its plan is approved with `approve_moves` |
| `dismiss_rule_files` | `fileIds` | nothing | Rules speak of these files again only when they change |
| `get_recent_files` | none | `RecentFiles` | Files opened from Neofile, changed or new, by day. Without private folders |
| `forget_opened_files` | none | nothing | Clears the record of opened files |
| `list_private_folders`, `add_private_folder`, `remove_private_folder` | none, none, `folderId` | `PrivateFolder[]`, `boolean`, nothing | Adding opens the system's folder dialog in Rust, so no path comes from the interface |
| `cancel_export` | none | nothing | Stops the export that runs, if there is one |
| `export_report` | `groupId`, `files`, `notes`, `format` | `number` or `null` | The files and notes of a tag or collection, as `word`, `markdown` or `pdf`. Saved like `export_data`. The number counts letters that a PDF shows as boxes; `null` means cancelled |
| `list_tables` | `fileId` | `TableList` | The tables of a Word, Excel, CSV or PDF file, read in the worker. `doubt` says why one from a PDF may be wrong |
| `export_table` | `fileId`, `number` | `TableExport` or `null` | CSV. Rust opens the save dialog. Cells that start like a formula are guarded |
| `plan_extract` | `fileId`, `chosen` | `ExtractPlan` or `null` | Rust opens the folder picker. Writes nothing. `chosen` are paths as shown inside the ZIP; none means all |
| `approve_extract` | `planId` | `ExtractReport` | Writes into a new folder and never replaces a file. Each plan works once |
| `cancel_extract`, `get_extract_progress`, `reveal_extracted` | none | nothing, `ExtractProgress` or `null`, nothing | |
| `list_versions` | `cursor?` | `Page<VersionGroup>` | Likely versions, each file with its reason. No file is called the right one |
| `set_versions_apart` | `fileId`, `others`, `apart` | nothing | `apart: false` takes it back |
| `knowledge_entities`, `knowledge_entity` | `kind`; `kind`, `key` | `Entities`, `Evidence[]` | People, organisations and topics, each with the line it is in. Found from stored text and kept in memory only; at most 20,000 documents, the newest first |
| `knowledge_timeline` | `all` | `TimelineList` | Dates of birth only with `all`. Unclear dates are listed apart |
| `knowledge_deadlines` | none | `Deadlines` | Reminders that are due and coming deadlines |
| `correct_date`, `set_reminder` | `fileId`, `key`, `day` and `clear`, or `daysBefore` | nothing | `key` is a large number sent as text |
| `check_documents` | `items` | `CheckResult[]` | A list of 1 to 50 lines, not stored. Help, not legal or financial advice |
| `get_file_facts` | `fileId` | `FileFacts` | Dates, amounts and organisations of one document, and related files |

One job runs at a time, whatever its kind; the others are `queued` in the index and start by themselves, the
longest waiting first. A paused job keeps its turn, so the others wait for it. When the app is closed, the
running job goes back to the queue and goes on at the next start, and a paused one stays paused. After a
crash the job that ran is `interrupted` and is not started by itself, because it may be the cause; the
others go on. A new kind of job, such as reading text, needs a `JobKind` and a task in
`crates/core/src/jobs.rs`; its word is stored without a migration.

`performance.mode` decides how hard a job works. Eco: one thread at the lowest priority that rests as long
as it works. Balanced: four threads below normal priority. Performance: four to eight threads at normal
priority. A change reaches a running job at once, except for the number of threads. On Linux, where an app
may lower its priority but not raise it again, a faster mode reaches full speed with the next job.

On battery every mode works as Eco while `performance.ecoOnBattery` is on. In quiet hours, and on Windows while
a full-screen app is open, jobs wait: they are `paused` with the reason in `held`, and go on by themselves.
`resume_scan` lets work go on until that cause is over. A running job looks at the PC once a second. Moves the
person approved are not held.

`performance.memoryLimit` reaches the program that reads documents with the next document. A document that
needs more is noted as `crashed` or read only in part, and is read again after the limit was raised.

When the queue runs empty, the core decides whether that is worth a notification and hands it to the app,
which shows it unless its window is in front (`crates/core/src/notices.rs`). No command sends one, and the
interface cannot. Windows shows it from an icon near the clock that goes away with it; choosing it brings
the window to the front. On Linux it goes through `notify-send`, if the desktop has it.

A check for copies is listed with the scans and has `kind: "copies"`. A check that was stopped goes on
from where it was, because the results are stored as they come. If skip rules were lost in a rebuild, the
interface must not start a scan by itself: it could read what the person had left out.

A scan that the schedule started has `automatic: true`. The schedule never cancels a scan of the person.

Settings are a map of key to text, and `set_setting` returns the whole map. Switches are `on` or
`off`. The map holds only what works in this version, and the interface hides the rest. Rust itself applies
`general.rememberWindow`, `performance.mode`, `performance.memoryLimit`, `search.includeOffline`, `scan.skipSystem`, `scan.skipHidden` and
`privacy.redactLogs`; the others are kept for the interface. `general.welcomeDone`,
`general.askHintDone`, `general.fileDetails`, `general.lastScreen`, and the widths `appearance.railWidth` and
`appearance.detailsWidth` ("auto", or pixels at a text size of 100%) are remembered and not shown.

## Progress

There are no events. While a job runs or waits the interface calls `list_scan_jobs` twice a second. This needs no event permission, and nothing is missed after a reload. A drive
that appears or disappears is noticed at the next scan.

## Main types

```ts
type Page<T> = { items: T[]; nextCursor: string | null };

type Root = {
  id: number; displayPath: string;
  status: "ready" | "scanning" | "paused" | "unavailable";
  lastScanMs: number | null;   // the last scan that finished
  files: number;               // files that search can find
};

type AddedRoots = { added: Root[]; refused: { name: string; message: string }[] };

type ScanJob = {
  id: number; kind: "scan" | "copies" | "texts" | "meaning" | "moves";
  rootId: number;              // 0 for every kind that is about all folders
  state: "queued" | "running" | "paused" | "completed" | "cancelled" | "failed" | "interrupted";
  filesSeen: number; bytesSeen: number; errors: number;
  filesTotal: number | null;   // files to compare or read; null for a scan and until it is known
  startedMs: number; finishedMs: number | null;
  currentFolder: string | null;  // inside the chosen folder, only during a scan; "" is the folder itself
  held: "quietHours" | "fullScreen" | "lowBattery" | null;  // why it is paused by itself; resuming lets it go on until that is over
};

type ImportPreview = {
  id: number;
  changes: { key: string; from: string; to: string; weaker: boolean }[];  // weaker: hides or skips less
  rules: { kind: "path" | "dir_name" | "extension"; pattern: string }[];  // would be added
};

type ScanError = { id: number; path: string; reason: string };

type PrivacyStatus = {
  indexPath: string; indexBytes: number; logPath: string;
  encrypted: boolean; networkFeatures: string[];
};

type SearchQuery = {
  text: string;
  rootId?: number; extensions?: string[];
  minSize?: number; maxSize?: number;
  modifiedAfterMs?: number; modifiedBeforeMs?: number;
  sort: "relevance" | "name" | "size" | "modified"; descending: boolean;
  cursor?: string; limit?: number;
};

type FileGroup = {
  id: number; kind: "tag" | "collection" | "bookmarks" | "notes"; name: string;
  files: number;               // 0 inside FileDetails, where they are not counted
};
type SimilarFile = {
  file: FileRow; percent: number;   // an estimate in steps of 5, at most 95 unless `sameText`
  sameText: boolean; sameName: boolean;
};
type SimilarGroup = { file: FileRow; others: SimilarFile[]; more: number };  // `file` is the oldest

type CompareSide = { passageId: number; place: Place; text: TextPart[] };    // words that differ are hits
type CompareRow = {
  change: number | null;       // null: the same on both sides
  left: CompareSide | null; right: CompareSide | null;
  skipped: number;             // without sides: equal parts left out here
};
type Comparison = {
  left: FileRow; right: FileRow; changes: number; rows: CompareRow[];
  cut: boolean; partial: boolean;
};

type EmptyFolder = { id: number; displayPath: string };
type GroupFile = { file: FileRow; addedMs: number; note: string | null };

type SavedChoices = {          // what was chosen, never what was found
  text: string; inside: boolean; meaning: boolean; type: string | null;
  minSize: number | null; maxSize: number | null;
  period: "today" | "week" | "month" | "year" | null;  // counted back from the day of the search
  modifiedAfterMs: number | null; modifiedBeforeMs: number | null;
  rootId: number | null; sort: Sort | null; descending: boolean;
};
type SavedSearch = {
  id: number; name: string; search: SavedChoices;
  folderGone: boolean;         // its folder was removed, so it must not be run
};

type FileRow = {
  id: number; name: string; displayFolder: string; extension: string;
  size: number; modifiedMs: number | null; missing: boolean; cloudOnly: boolean;
};

type FileDetails = FileRow & {
  createdMs: number | null;
  openable: boolean;           // false for programs, scripts and unclear types
  copies: number;
  text: { problem: string | null; partial: boolean } | null;  // null when its text was not read
  archive: boolean;            // `list_archive` can list it
  groups: FileGroup[];         // its tags and collections
  bookmarked: boolean;
  note: string | null;
};

type ArchiveRow = {
  name: string; extension: string; folder: boolean;
  size: number;                // unpacked, as the ZIP claims; for a folder, everything below it
  files: number;
  modified: string | null;     // local time where it was packed; a ZIP stores no time zone
  note: "nested" | "password" | "link" | "unsafe_name" | null;
};
type ArchivePage = {
  problem: string | null;      // why the ZIP was refused; everything else is empty then
  items: ArchiveRow[]; nextCursor: string | null;
  files: number; size: number; // in the whole ZIP
  nested: boolean;             // it holds other archives, which are never opened
  complete: boolean;
};

type Place = {
  kind: "page" | "slide" | "slideNotes" | "sheet" | "row" | "section" | "note" | "lines" | "time";
  number: number | null;       // from 1: the page, slide, row, paragraph or first line; null for a photo.
                               // For "time" the second at which it is said, from 0
  label: string | null;        // name of the sheet or heading, taken from the document
  confidence: number | null;   // 0 to 100, for text recognised from a picture
};
type TextPart = { text: string; hit: boolean };
type ContentHit = { id: number; file: FileRow; place: Place; snippet: TextPart[] };
type TextPage = {
  items: { id: number; place: Place; text: TextPart[] }[];
  hasEarlier: boolean; hasLater: boolean;
};
type TextSummary = { read: number; partial: number; problems: number; scans: boolean };  // scans: can read them

type DuplicateSummary = {
  checkedMs: number | null;    // the last check that finished
  outdated: boolean;           // files were added or changed since
  groups: number; extraBytes: number;
  notConnected: number;        // folders whose files are left out
};

type DuplicateGroup = {
  fileId: number; name: string; extension: string;  // one of the files
  size: number; copies: number; extraBytes: number;
};

type CopyRow = {
  id: number; name: string; displayFolder: string; modifiedMs: number | null;
  sameFile: boolean;           // another name (hard link) of a file listed before it
};

type StorageSummary = {
  files: number; bytes: number; cloudBytes: number;
  byExtension: { extension: string; files: number; bytes: number }[];
  byFolder: { displayPath: string; loose: boolean; files: number; bytes: number }[];  // the 50 largest
  byDrive: { name: string; capacity: number | null; connected: boolean; files: number; bytes: number }[];
  byRoot: { rootId: number; bytes: number }[];
};

type FileDates = {
  days: { startMs: number; files: number }[];  // 30, oldest first, the last one is today
  // Each file is in one of these. `pastDays` is the same 30 days; `notKnown` has no date, or one still to come.
  ages: { pastDays: number; pastYear: number; oneToTwoYears: number; twoToFiveYears: number; older: number; notKnown: number };
};

type LooseFolder = { id: number; displayPath: string; files: number };

type MovePlan = {
  id: number; folder: string; by: "type" | "month"; more: boolean;
  items: {
    number: number; name: string; newFolder: string; newName: string;
    renamed: boolean;            // the name is taken there, so the file would get a new one
    problem: string | null;      // why it cannot be moved
  }[];
};

type Change = {
  id: number; by: "type" | "month"; folder: string; createdMs: number;
  state: "moving" | "undoing" | "ended";
  moved: number; kept: number; returned: number;  // where the files are now
};

type ChangeItem = {
  id: number; from: string; to: string;  // inside the approved folder
  state: "waiting" | "moving" | "moved" | "kept" | "returning" | "returned";
  reason: string | null;
};

type RebuildResult = {
  folders: number; foldersKept: boolean; rulesKept: boolean; settingsKept: boolean; libraryKept: boolean;
};

type Exclusion = {
  id: number; rootId: number | null;
  kind: "path" | "dir_name" | "extension"; pattern: string;
};

type AppError = { code: ErrorCode; message: string };
type ErrorCode =
  | "NOT_FOUND" | "NOT_ALLOWED" | "PERMISSION_DENIED" | "UNAVAILABLE"
  | "ALREADY_RUNNING" | "INVALID_INPUT" | "NOT_OPENABLE" | "INDEX_DAMAGED"
  | "INDEX_TOO_NEW" | "LOCKED" | "INTERNAL";
```

- `errors` counts everything skipped, links included.
- `reason` is one of `permission_denied`, `not_found`, `in_use`, `unreadable`, `cloud_only` (a folder
  whose list is only in the cloud) and `link_skipped`. A failed scan has `root_unavailable`, or
  `root_replaced` when a different drive or a link is now in the folder's place.
- A check for copies adds `changed` (not the file that was scanned, or changed while it was read) and
  `same_file` (another name of a file already compared). Its `path` is the full path; a scan gives the path
  inside the folder.
- Reading documents adds `password_protected`, `damaged`, `wrong_type`, `not_text`, `unsupported`, `too_large`,
  `too_many_entries`, `suspicious_compression`, `hostile`, `timed_out`, `crashed` and `internal`. Such a file is not
  tried again until it changes.
- A file that was not moved has `name_taken`, `changed`, `in_use`, `no_folder`, `disk_full`, `other_drive`,
  `stopped`, or one of the reasons above.
- `missing` means that the folder or its drive could not be reached at the last scan. Files found to
  be deleted are left out of results.
- `INDEX_TOO_NEW` means a newer version of Neofile made the index, or the vault. It is not changed.
- `LOCKED` means the window is locked. The interface then shows only the lock.

`message` is plain text for the person. It must not contain file contents or a stack trace.

## The AI programs

The app never opens a model and has no connection to one. `src-tauri/src/ai.rs` asks `crates/model-runner`, which
starts `neofile-model-host`; that locks itself down and starts `llama-server` inside. Both must be next to the app
(`llama-server` in the folder `llama`); without them the feature is hidden. A model gets the question and passages
from the index, never a file or a path. File names go to it only for a suggested name and for a request in the person's
own words, and folder names also for a rule. Its answer is text: it cannot start a command. The types `AiStatus`, `ChosenModel`,
`MeaningSummary`, `Question`, `AiTask` and `AiWork` are in `ui/src/bridge/types.ts`, like those of the space map, history,
suggestions and exports. A question, other work and their results are kept in memory only
and never logged. A model that is not used is closed after 5 minutes.

## Rules

- Every command checks its input in Rust, even when the interface has already checked it.
- No command accepts a file path, a shell command or SQL.
- The core looks up the ID, then checks again that the file is still inside an approved folder.
- A long task returns a job at once and can be cancelled. `export_data` answers when it is done instead, and
  `cancel_export` stops it.
- The interface discards results from an older search when a newer one has been sent.

## The document worker

The core never parses a document. It asks a `DocumentReader` (`crates/core/src/texts.rs`), which the app supplies in
`src-tauri/src/documents.rs`: that starts `neofile-extract-worker`, which in turn starts `neofile-extract-pdf` for
a PDF. Both programs must be next to the app; without them the feature is hidden. The core checks and opens the
file, and only the open file and its type go to the worker, never its name or path. The messages are in
`crates/protocol`. Limits, a crash or a hang cost only the document that caused them.

The core keeps at most 8 MiB of text for each document and removes control characters. Text goes when the file
changes, is deleted or skipped, when its folder is removed, and at once when `search.contents` is switched off.
