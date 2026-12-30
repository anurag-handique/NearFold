//! The shapes sent to the interface. Kept in step with docs/CONTRACTS.md and ui/src/bridge.

use crate::policy::ExclusionKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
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
    /// Moves the files a person approved, or moves them back.
    Moves,
}

impl JobKind {
    /// The word stored in the index.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scan => "scan",
            Self::Copies => "copies",
            Self::Moves => "moves",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Scan, Self::Copies, Self::Moves]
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Relevance,
    Name,
    Size,
    Modified,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct SearchQuery {
    pub text: String,
    pub root_id: Option<i64>,
    /// Lower or upper case, without the dot.
    pub extensions: Vec<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub modified_after_ms: Option<i64>,
    pub modified_before_ms: Option<i64>,
    pub sort: Sort,
    pub descending: bool,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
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
    /// Parts of Nearfold itself that use the network. WebView2 is not covered by this.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    /// Into folders such as Documents and Pictures.
    Type,
    /// Into folders such as 2025-03, by the date a file was last changed.
    Month,
}

impl SortBy {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Month => "month",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "month" => Self::Month,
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
