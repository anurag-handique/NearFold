//! The shapes sent to the interface. Kept in step with docs/CONTRACTS.md and ui/src/bridge.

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
    Running,
    Paused,
    Completed,
    Cancelled,
    Failed,
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanJob {
    pub id: i64,
    pub root_id: i64,
    pub state: JobState,
    pub files_seen: i64,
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
