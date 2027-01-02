//! The shapes sent to the interface. Kept in step with docs/CONTRACTS.md and ui/src/bridge.

use crate::policy::ExclusionKind;
use neofile_storage_insights::Category;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

impl<T> Page<T> {
    /// From one item more than the page holds, if there are that many. The last id shown leads on.
    pub(crate) fn of(mut items: Vec<T>, size: i64, id: impl Fn(&T) -> i64) -> Self {
        let more = items.len() as i64 > size;
        items.truncate(size as usize);
        let next_cursor = items
            .last()
            .filter(|_| more)
            .map(|item| id(item).to_string());
        Self { items, next_cursor }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RootStatus {
    Ready,
    Scanning,
    Paused,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: i64,
    pub display_path: String,
    pub status: RootStatus,
    pub last_scan_ms: Option<i64>,
    /// Files that can be found by searching.
    pub files: i64,
    /// It is scanned by itself when something in it changes.
    pub watched: bool,
}

/// What became of the folders that were picked together. One that is refused does not stop the others.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AddedRoots {
    pub added: Vec<Root>,
    pub refused: Vec<RefusedRoot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefusedRoot {
    /// Its name, without the folders above it.
    pub name: String,
    /// Why, as plain text for the person.
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    /// Waits for the job before it.
    Queued,
    Running,
    Paused,
    Completed,
    Cancelled,
    Failed,
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    /// Lists the files of one folder.
    Scan,
    /// Finds exact copies in every folder. Its `root_id` is 0.
    Copies,
    /// Reads the text of new and changed documents in every folder. Its `root_id` is 0.
    Texts,
    /// Makes vectors for search by meaning, from the text in the index. Its `root_id` is 0.
    Meaning,
    /// Moves the files a person approved, or moves them back.
    Moves,
}

impl JobKind {
    /// The word stored in the index.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scan => "scan",
            Self::Copies => "copies",
            Self::Texts => "texts",
            Self::Meaning => "meaning",
            Self::Moves => "moves",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [
            Self::Scan,
            Self::Copies,
            Self::Texts,
            Self::Meaning,
            Self::Moves,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == text)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanJob {
    pub id: i64,
    pub kind: JobKind,
    pub root_id: i64,
    pub state: JobState,
    pub files_seen: i64,
    /// How many files there are to look at. Only while finding copies, once it is known.
    pub files_total: Option<i64>,
    /// The size of the files found by a scan, or how much was read to find copies.
    pub bytes_seen: i64,
    /// Everything skipped, links included.
    pub errors: i64,
    pub started_ms: i64,
    pub finished_ms: Option<i64>,
    /// Only while the scan is running.
    pub current_folder: Option<String>,
    /// Why it is paused, when the person did not do that.
    pub held: Option<Hold>,
    /// It started by itself: a watched folder changed, or it was time.
    pub automatic: bool,
}

/// How a watched folder is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WatchState {
    Watching,
    /// Not every change is noticed yet.
    Starting,
    Paused,
    // For all that follow, the folder is scanned from time to time instead.
    Gone,
    /// A network or removable drive.
    NotSupported,
    /// The system does not watch more folders.
    TooMany,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFolder {
    pub root_id: i64,
    pub state: WatchState,
}

/// Why a scheduled scan waits although it is time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HeldScan {
    Paused,
    Settling,
    Battery,
    PersonActive,
    IdleUnknown,
    RetryLater,
}

/// Scans that start by themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticStatus {
    /// Only the watched ones.
    pub folders: Vec<WatchedFolder>,
    pub paused: bool,
    /// `None` while paused means until the person ends it.
    pub paused_until_ms: Option<i64>,
    pub scheduled: bool,
    /// A scan of the schedule runs or waits for another job.
    pub running: bool,
    pub next_ms: Option<i64>,
    pub held: Option<HeldScan>,
}

/// What makes background work wait by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Hold {
    QuietHours,
    FullScreen,
    LowBattery,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanError {
    pub id: i64,
    pub path: String,
    /// A fixed word such as `permission_denied`; the interface turns it into a sentence.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exclusion {
    pub id: i64,
    /// `None` applies to every folder.
    pub root_id: Option<i64>,
    pub kind: crate::ExclusionKind,
    pub pattern: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Relevance,
    Name,
    Size,
    Modified,
}

/// What belongs together in a list of files. The order of the query holds inside each group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    #[default]
    None,
    Type,
    /// Today, yesterday, the past 7 days, the past 30 days, this year, older, and no date.
    Date,
    Folder,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SearchQuery {
    pub text: String,
    pub root_id: Option<i64>,
    /// Inside any of these folders, at any depth. Everywhere if there is none.
    pub folder_ids: Vec<i64>,
    /// Lower or upper case, without the dot.
    pub extensions: Vec<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub modified_after_ms: Option<i64>,
    pub modified_before_ms: Option<i64>,
    pub sort: Sort,
    pub descending: bool,
    pub group: GroupBy,
    /// Only in a search by name: small and large letters have to be the same.
    pub match_case: bool,
    /// Only in a search by name: "art" does not find "party".
    pub whole_words: bool,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// When files were last changed, by the days of this computer's own time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Days {
    /// The past days. 1 is today alone.
    Past(u32),
    Yesterday,
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
    /// The first and the last year.
    Years(Option<i32>, Option<i32>),
}

/// Counted back from the day of the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Period {
    Today,
    Week,
    Month,
    Year,
}

/// What the person chose on the Files screen, as it is saved. The interface turns it into a `SearchQuery`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SavedChoices {
    pub text: String,
    /// Search the text of documents instead of names.
    pub inside: bool,
    /// Search documents by what they mean. Older saved searches do not say.
    #[serde(default)]
    pub meaning: bool,
    /// A group of file types, such as `pdf` or `image`.
    #[serde(rename = "type")]
    pub file_type: Option<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub period: Option<Period>,
    /// Fixed dates, only without a period.
    pub modified_after_ms: Option<i64>,
    pub modified_before_ms: Option<i64>,
    pub root_id: Option<i64>,
    /// `None` uses the order from the settings.
    pub sort: Option<Sort>,
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSearch {
    pub id: i64,
    pub name: String,
    pub search: SavedChoices,
    /// It was limited to a folder that is no longer in Neofile.
    pub folder_gone: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub id: i64,
    pub name: String,
    pub display_folder: String,
    pub extension: String,
    pub size: i64,
    pub modified_ms: Option<i64>,
    /// The folder's drive could not be reached at the last scan.
    pub missing: bool,
    pub cloud_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyStatus {
    pub index_path: String,
    pub index_bytes: u64,
    pub log_path: String,
    pub encrypted: bool,
    /// Parts of Neofile itself that use the network. WebView2 is not covered by this.
    pub network_features: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDetails {
    #[serde(flatten)]
    pub file: FileRow,
    pub created_ms: Option<i64>,
    /// False for programs, scripts and unclear types, which can only be shown in their folder.
    pub openable: bool,
    /// Other files with the same contents, as far as is known.
    pub copies: i64,
    /// `None` when its text was not read.
    pub text: Option<DocumentText>,
    /// What is inside it can be listed.
    pub archive: bool,
    /// Tables can be looked for in it.
    pub tables: bool,
    /// There may be speech in it that can be written down.
    pub recording: bool,
    /// Its tags and collections. `files` is not counted here.
    pub groups: Vec<FileGroup>,
    pub bookmarked: bool,
    /// What the person wrote about it.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    Tag,
    Collection,
    /// Every file with a bookmark. Always there, so it cannot be made, renamed or deleted.
    Bookmarks,
    /// Every file with a note. Always there as well.
    Notes,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileGroup {
    pub id: i64,
    pub kind: GroupKind,
    pub name: String,
    /// Files in it that are still there.
    pub files: i64,
}

/// A document and later ones that are likely to be related to it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimilarGroup {
    pub file: FileRow,
    pub others: Vec<SimilarFile>,
    /// Members that are not in `others`, because there are too many.
    pub more: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimilarFile {
    pub file: FileRow,
    /// Wording in common with the first file: an estimate, unless the text is the same.
    pub percent: i64,
    pub same_text: bool,
    /// The names differ only in numbers and words such as "final".
    pub same_name: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub left: FileRow,
    pub right: FileRow,
    pub changes: i64,
    pub rows: Vec<CompareRow>,
    /// There are more changes than rows were given for.
    pub cut: bool,
    /// Some of the text of one of them was not read.
    pub partial: bool,
    /// The index has no text for one of them, so nothing could be compared.
    pub unread: bool,
}

/// What does not count as a difference. Line ends, blank lines and spaces around a line never do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CompareOptions {
    pub ignore_space: bool,
    pub ignore_case: bool,
    /// For HTML and JSX: the order of the attributes inside a tag.
    pub ignore_attribute_order: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareRow {
    /// The number of the change this belongs to, from 1. `None`: the same on both sides.
    pub change: Option<i64>,
    pub left: Option<CompareSide>,
    pub right: Option<CompareSide>,
    /// Without sides: how many equal pieces are left out here.
    pub skipped: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareSide {
    pub passage_id: i64,
    pub place: Place,
    /// Words that differ are marked, when enough of the rest is the same.
    pub text: Vec<TextPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyFolder {
    pub id: i64,
    pub display_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupFile {
    pub file: FileRow,
    /// When it was put in the group. For notes, when the note was last changed.
    pub added_ms: i64,
    pub note: Option<String>,
}

/// One item of an archive, as the archive describes it. The name comes from the archive: never use it as
/// a path.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArchiveItem {
    /// With `/` between folders.
    pub name: String,
    pub folder: bool,
    pub size: i64,
    /// Such as `2026-05-20T16:30:00`: the time where it was packed, because no time zone is stored.
    pub modified: Option<String>,
    /// Another archive, which is never opened.
    pub nested: bool,
    pub encrypted: bool,
    pub link: bool,
    /// The name leads out of the folder or could not be a file name.
    pub unsafe_name: bool,
}

/// A file or folder inside an archive. Only ever shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRow {
    pub name: String,
    pub extension: String,
    pub folder: bool,
    /// Unpacked, as the archive claims. For a folder, everything below it.
    pub size: i64,
    /// Files below a folder; 1 for a file.
    pub files: i64,
    pub modified: Option<String>,
    /// `nested`, `password`, `link` or `unsafe_name`.
    pub note: Option<&'static str>,
}

/// One folder of an archive.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivePage {
    /// Why it could not be listed: a fixed word such as `hostile`. Everything else is empty then.
    pub problem: Option<String>,
    pub items: Vec<ArchiveRow>,
    pub next_cursor: Option<String>,
    /// In the whole archive.
    pub files: i64,
    pub size: i64,
    /// Some archives inside this one were not opened.
    pub nested: bool,
    pub complete: bool,
}

/// What became of a document whose text was looked at.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentText {
    /// Why it could not be read: a fixed word such as `password_protected`.
    pub problem: Option<String>,
    /// Some of the text is missing.
    pub partial: bool,
}

/// What part of a document a passage is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceKind {
    /// A page of a PDF.
    Page,
    Slide,
    SlideNotes,
    /// A row of a sheet, whose name is the label.
    Sheet,
    /// A row of a CSV file.
    Row,
    /// A paragraph. The label is the heading above it.
    Section,
    /// Text outside the main text, such as a footnote. The label says which.
    Note,
    /// Lines of a text file. The label is the heading above them, if there are headings.
    Lines,
    /// What is said in a recording. The number is the second at which it starts, counted from 0.
    Time,
}

impl PlaceKind {
    const ALL: [(Self, &str); 9] = [
        (Self::Page, "page"),
        (Self::Slide, "slide"),
        (Self::SlideNotes, "slide_notes"),
        (Self::Sheet, "sheet"),
        (Self::Row, "row"),
        (Self::Section, "section"),
        (Self::Note, "note"),
        (Self::Lines, "lines"),
        (Self::Time, "time"),
    ];

    pub(crate) fn as_str(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(kind, _)| *kind == self)
            .map_or("section", |(_, text)| text)
    }

    pub(crate) fn parse(text: &str) -> Self {
        Self::ALL
            .iter()
            .find(|(_, known)| *known == text)
            .map_or(Self::Section, |(kind, _)| *kind)
    }
}

/// Where a passage is in its document.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub kind: PlaceKind,
    /// Counted from 1, but seconds from 0.
    pub number: Option<i64>,
    /// Taken from the document. Only ever shown as plain text.
    pub label: Option<String>,
    /// From 0 to 100, for text recognised from a picture: the engine's own estimate.
    pub confidence: Option<f64>,
    /// For a document inside a ZIP file: its full name there. Never use it as a path.
    pub inside: Option<String>,
}

/// A piece of a document's text, as a reader hands it over.
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub place: Place,
    pub text: String,
}

/// Plain text, with the parts that match the search marked.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPart {
    pub text: String,
    pub hit: bool,
}

/// One place inside one file where the search text was found.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentHit {
    /// The passage, for showing it.
    pub id: i64,
    pub file: FileRow,
    pub place: Place,
    pub snippet: Vec<TextPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassageRow {
    pub id: i64,
    pub place: Place,
    pub text: Vec<TextPart>,
}

/// Part of a document's text, in reading order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPage {
    pub items: Vec<PassageRow>,
    pub has_earlier: bool,
    pub has_later: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSummary {
    /// Documents whose text can be searched.
    pub read: i64,
    /// Those of them with some of the text missing.
    pub partial: i64,
    /// Documents that could not be read.
    pub problems: i64,
    /// Whether scanned pages can be read, if the person chooses it.
    pub scans: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSummary {
    /// When copies were last looked for to the end.
    pub checked_ms: Option<i64>,
    /// Files were added or changed since, so there may be more copies.
    pub outdated: bool,
    pub groups: i64,
    /// What the copies use beyond one of each.
    pub extra_bytes: i64,
    /// Folders whose drive is not there. Their files are left out.
    pub not_connected: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// One of the files, which stands for the group.
    pub file_id: i64,
    pub name: String,
    pub extension: String,
    /// Of each file.
    pub size: i64,
    pub copies: i64,
    pub extra_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyRow {
    pub id: i64,
    pub name: String,
    pub display_folder: String,
    pub modified_ms: Option<i64>,
    /// Another name (hard link) of a file listed before it, which uses no extra space.
    pub same_file: bool,
}

/// File sizes added up, not space on the disk.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSummary {
    pub files: i64,
    pub bytes: i64,
    /// The part of `bytes` that is only in the cloud.
    pub cloud_bytes: i64,
    pub by_extension: Vec<ExtensionUse>,
    /// The largest folders directly inside the approved ones.
    pub by_folder: Vec<FolderUse>,
    pub by_drive: Vec<DriveUse>,
    pub by_root: Vec<RootUse>,
}

/// By the day of their last change.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDates {
    /// The past 30 days, oldest first. The last one is today.
    pub days: Vec<DayFiles>,
    pub ages: FileAges,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayFiles {
    /// Midnight, where the person is.
    pub start_ms: i64,
    pub files: i64,
}

/// Each file is in one of these, so they add up to all files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileAges {
    /// The same 30 days.
    pub past_days: i64,
    /// Before those days, and within a year.
    pub past_year: i64,
    pub one_to_two_years: i64,
    pub two_to_five_years: i64,
    pub older: i64,
    /// Without a date, or with one that is still to come.
    pub not_known: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RootUse {
    pub root_id: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionUse {
    pub extension: String,
    pub files: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderUse {
    pub display_path: String,
    /// The files directly in an approved folder, not those in its folders.
    pub loose: bool,
    pub files: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveUse {
    pub name: String,
    /// The size of the whole drive, when the system says.
    pub capacity: Option<i64>,
    pub connected: bool,
    pub files: i64,
    pub bytes: i64,
}

/// What a rebuilt index still knows. A part counts as kept only if all of it could be read.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RebuildResult {
    pub folders: i64,
    pub folders_kept: bool,
    pub rules_kept: bool,
    pub settings_kept: bool,
    /// Saved searches, tags and collections.
    pub library_kept: bool,
}

/// A rule that applies in every folder, as it is kept in a file with settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkipRule {
    pub kind: ExclusionKind,
    pub pattern: String,
}

/// What a file with settings would change. Nothing has changed yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub id: i64,
    pub changes: Vec<SettingChange>,
    /// Skip rules that would be added. None is ever removed.
    pub rules: Vec<SkipRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingChange {
    pub key: &'static str,
    pub from: String,
    pub to: String,
    /// It would hide or protect less than now, so the person is asked about it.
    pub weaker: bool,
}

/// Where the window was, in physical pixels. The size is that of a window that is not maximized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// A folder that a rule can name: the number of its approved folder and the path inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulePlace {
    pub root: i64,
    pub name: String,
    pub path: String,
}

/// A rule that a model wrote from the person's words, to look at and edit. It is not kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRule {
    pub choices: RuleChoices,
    /// Made from the rule itself.
    pub text: String,
    /// What in the rule the person did not ask for, or asked for in vain.
    pub doubts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    /// Into folders such as Documents and Pictures.
    Type,
    /// Into folders such as 2025-03, by the date a file was last changed.
    Month,
    /// As the person's own rules suggest.
    Rules,
    /// As an AI model suggested, or as the person asked it to.
    Suggested,
}

impl SortBy {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Month => "month",
            Self::Rules => "rules",
            Self::Suggested => "suggested",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "month" => Self::Month,
            "rules" => Self::Rules,
            "suggested" => Self::Suggested,
            _ => Self::Type,
        }
    }
}

/// A folder with files of its own, which can be organised.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LooseFolder {
    pub id: i64,
    pub display_path: String,
    pub files: i64,
}

/// What would move where. Nothing has happened yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: i64,
    pub folder: String,
    pub by: SortBy,
    pub items: Vec<PlanItem>,
    /// There are more files than one plan holds.
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub number: i64,
    pub name: String,
    /// Where it is now, inside the folder that is organised. Empty for that folder itself.
    pub folder: String,
    /// Inside the folder that is organised.
    pub new_folder: String,
    pub new_name: String,
    /// The name is taken there, so the file would get a new one.
    pub renamed: bool,
    /// Why it cannot be moved at all.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeState {
    Moving,
    Undoing,
    Ended,
}

/// One approved plan, with what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub id: i64,
    pub by: SortBy,
    pub folder: String,
    pub created_ms: i64,
    pub state: ChangeState,
    /// In their new place now. These can be moved back.
    pub moved: i64,
    /// Never moved.
    pub kept: i64,
    /// Back in their old place.
    pub returned: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeItem {
    pub id: i64,
    /// Inside the approved folder, with '/' between names.
    pub from: String,
    pub to: String,
    /// `waiting`, `moving`, `moved`, `kept`, `returning` or `returned`.
    pub state: String,
    /// A fixed word that says why the last step was not done.
    pub reason: Option<String>,
}

/// How far search by meaning is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeaningSummary {
    /// Switched on, together with the search inside documents.
    pub on: bool,
    /// A model file that can be used is there.
    pub model: bool,
    /// Documents with text.
    pub documents: i64,
    /// Those that can be found by meaning.
    pub ready: i64,
}

/// Text from a document that may answer a question. It never goes to the interface as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundText {
    /// Its own number. Two texts can begin in the same passage.
    pub piece: i64,
    /// The passage it begins in.
    pub id: i64,
    pub file: FileRow,
    pub place: Place,
    /// The heading of the document, or else the name of the file.
    pub title: String,
    pub text: String,
    /// How close it is in meaning to what was asked, at most 1, and 0 if it is too far away to count. `None` if it was
    /// not compared.
    pub similarity: Option<f32>,
}

/// Where text for a question may come from. Nothing chosen means everywhere.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Within {
    pub root_id: Option<i64>,
    pub file_id: Option<i64>,
    /// In small letters, without the dot.
    pub extensions: Vec<String>,
}

/// A word of a question, as the documents know it.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownWord {
    pub word: String,
    /// How much it says. A word that stands in every document says next to nothing.
    pub weight: f32,
    /// What was probably meant, if no document has the word.
    pub meant: Vec<String>,
}

/// The storage history. Every number was measured at the end of a scan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageHistory {
    /// Oldest first. A month without a scan is not listed.
    pub months: Vec<StorageMonth>,
    /// Folders that were measured at least twice.
    pub folders: Vec<FolderGrowth>,
}

/// The last measurement of each folder in one calendar month (UTC).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageMonth {
    pub year: i64,
    /// From 1.
    pub month: u32,
    pub files: i64,
    pub bytes: i64,
    /// False when a folder that is known was not scanned in this month, so the total leaves it out.
    pub complete: bool,
}

/// How one folder changed over about the last 30 days, or since it was first measured.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderGrowth {
    pub display_path: String,
    pub from_ms: i64,
    pub to_ms: i64,
    pub files: i64,
    pub bytes: i64,
    /// The kind of file that changed the most, and by how much.
    pub most: Option<(Category, i64)>,
}

/// One line of what a suggestion is about.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionEntry {
    /// A folder's number for an archive candidate, otherwise a file's.
    pub id: i64,
    pub name: String,
    pub display_folder: String,
    pub files: i64,
    pub bytes: i64,
    pub modified_ms: Option<i64>,
}

/// What the person ticked for "Export my data".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportChoices {
    pub files: bool,
    pub text: bool,
    pub activity: bool,
    pub marks: bool,
    pub settings: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportFormat {
    Word,
    Markdown,
    Pdf,
}

impl ReportFormat {
    pub fn extension(self) -> &'static str {
        neofile_reports::Format::from(self).extension()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RecentKind {
    /// From Neofile.
    Opened,
    Added,
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RecentPeriod {
    Today,
    Yesterday,
    PastWeek,
    Earlier,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub file: FileRow,
    pub kind: RecentKind,
    pub at_ms: i64,
}

/// More files of one folder than are listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentMore {
    pub display_folder: String,
    pub files: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentGroup {
    pub period: RecentPeriod,
    pub files: Vec<RecentFile>,
    pub more: Vec<RecentMore>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFiles {
    pub groups: Vec<RecentGroup>,
    /// Opened at least twice from Neofile.
    pub often: Vec<RecentFile>,
    pub remembers_opened: bool,
    /// Only the newest files were looked at, so the numbers can be too low.
    pub cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WhereNow {
    Moved,
    /// No longer listed, but `files` may be it.
    Maybe,
    /// Deleted, skipped or somewhere else: that cannot be told.
    NotListed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HowSure {
    /// The index followed it.
    Followed,
    SameFile,
    /// Can be a copy that was there all along.
    SameContents,
    /// Not proof.
    SameNameSizeAndDate,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundAgain {
    pub file: FileRow,
    pub how_sure: HowSure,
}

/// A place where a file was, and where it may be now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormerPlace {
    pub name: String,
    pub display_folder: String,
    /// The scan that noticed it; it happened before that.
    pub noticed_ms: i64,
    pub now: WhereNow,
    pub files: Vec<FoundAgain>,
}

/// What a file rule suggests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum RuleAction {
    /// To a folder inside the same approved folder. May hold {year} and {month}.
    Move { to: String },
    /// A new name without its type. Holds {name}, and may hold {year}, {month} and {day}.
    Rename { name: String },
    /// Only lists the file.
    Tell,
}

/// A file rule as the person fills it in. Empty lists are no condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleChoices {
    pub name: String,
    /// The folder to look in, by its number in the index.
    pub folder: i64,
    pub below: bool,
    /// Also when a file only changed.
    pub changed: bool,
    pub types: Vec<String>,
    pub name_words: Vec<String>,
    pub text_words: Vec<String>,
    pub larger_than: Option<u64>,
    pub smaller_than: Option<u64>,
    pub action: RuleAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRule {
    pub id: i64,
    pub on: bool,
    /// What it does, in a sentence made from the rule itself.
    pub text: String,
    /// `folder` is 0 when that folder is not listed now.
    pub choices: RuleChoices,
    /// Why it cannot work now.
    pub problems: Vec<String>,
    /// Names of rules that would send a file round and round together with this one.
    pub circle: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRules {
    pub rules: Vec<FileRule>,
    /// Rules that could not be read any more.
    pub lost: usize,
    /// The approved folders in which rules look now.
    pub roots: Vec<RuleRoot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleRoot {
    pub id: i64,
    pub display_path: String,
}

/// A folder that a rule can look in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleFolder {
    pub id: i64,
    pub display_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleMatch {
    pub file_id: i64,
    pub name: String,
    pub display_folder: String,
    /// The folder it would go to; `None` when it stays.
    pub new_folder: Option<String>,
    pub new_name: Option<String>,
    /// The name is taken there, so it would get a number.
    pub renamed: bool,
    pub problem: Option<String>,
}

/// What a rule would do with the files that are there now. Changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RulePreview {
    pub id: i64,
    pub text: String,
    /// The first ones.
    pub files: Vec<RuleMatch>,
    pub matches: usize,
    /// Files whose text is not known, so that they may match.
    pub unknown: usize,
    /// Stopped before the end, so the rule cannot be switched on with it.
    pub cancelled: bool,
}

/// What the rules that are on suggest for new files.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSuggestions {
    /// To be approved like any other plan. An item's number is also its place in `files`.
    pub plan: Plan,
    /// The file and the rule of each item of the plan.
    pub files: Vec<RuleReason>,
    /// Files that a rule only tells about.
    pub told: Vec<ToldFile>,
    pub unknown: usize,
    pub broken: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleReason {
    pub file_id: i64,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToldFile {
    pub rule: String,
    pub file: FileRow,
}

/// A folder that recent files leaves out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateFolder {
    pub id: i64,
    pub display_path: String,
}
