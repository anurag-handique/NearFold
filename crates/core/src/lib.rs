//! Neofile core library.
//!
//! This crate must not depend on Tauri or on the interface, so it can be tested alone.
//! It reads names, sizes and dates. Contents are read only to find exact copies, when the person asks for
//! that, and the first few KiB to recognise the type of a file they select. It never reads the text of a
//! document itself, nor the list of what is in a ZIP file: a [`DocumentReader`] given by the app does, and
//! this crate stores the text it finds. It never changes what is in a file. `organise` moves files to other
//! folders, after the person approved each move; nothing else changes where files are. `leaving` deletes a file
//! whose checked copy is in the encrypted vault, after the person approved that; nothing else deletes one. The only files it
//! writes are its own index, journal, storage history and log, in the data folder it is given, and a file with
//! settings, exported data, a table or a report where the person asks for one. When the person asks to
//! open a file, it checks the file and hands it to the system, which starts the usual app.

mod archive;
mod assist;
mod automatic;
mod backup;
mod code;
mod compare;
mod content;
mod copies;
mod db;
mod empty;
mod engine;
mod error;
mod export;
mod extract;
mod file_rules;
mod groups;
mod index;
mod insights;
mod jobs;
mod knowledge;
mod leaving;
mod log;
mod meaning;
mod notices;
mod opening;
mod organise;
mod pieces;
mod platform;
mod policy;
mod rebuild;
mod recent;
mod saved;
mod scanner;
mod search;
mod settings;
mod similar;
mod storage;
mod tables;
mod texts;
mod transcript;
mod transfer;
mod types;
mod versions;

pub use assist::{Place as NewPlace, ReadFile, TextOf};
pub use automatic::{Clock, IdleTime};
pub use backup::SettingsBackup;
pub use code::{CodeHit, CodeMap, CodeProject, CodeSearch, ConfigFile};
pub use engine::{Engine, Parts};
pub use error::{Error, ErrorCode, Result};
pub use extract::{ExtractPlan, ExtractProgress, ExtractReport, SkippedItem, Unpacked};
pub use index::Index;
pub use knowledge::{
    CheckItem, CheckResult, DateRow, DeadlineRow, Deadlines, Entities, EntityRow, Evidence,
    FactValue, FileFacts, GraphEdge, GraphNode, GraphPoint, GraphView, NoticeRow, OpenDate,
    RelatedFile, TimelineList,
};
pub use leaving::Original;
pub use meaning::{MeaningModel, TOO_LONG};
pub use neofile_name_match::{file_words, typed as typed_name};
pub use neofile_rules::{MODEL_EXAMPLE as MODEL_RULE_EXAMPLE, model_schema as model_rule_schema};
pub use neofile_schedule::Time;
pub use neofile_storage_insights::{
    Category,
    cleanup::{Kind as SuggestionKind, Suggestion},
    map::{Level as SpaceLevel, SpaceMap},
};
pub use neofile_watch::Timing as WatchTiming;
pub use notices::{Notice, Notify, show_notice};
pub use opening::{Launcher, SystemLauncher};
pub use platform::{idle_seconds, is_pc_locked, surroundings};

/// Opens a page of Neofile's own site in the person's browser. Never for an address from a document.
pub fn open_web_page(address: &'static str) -> Result<()> {
    if !address.starts_with("https://") {
        return Err(Error::new(ErrorCode::NotAllowed, "This is not a web page."));
    }
    platform::open_with_usual_app(std::path::Path::new(address)).map_err(|_| {
        Error::new(
            ErrorCode::Unavailable,
            "Your web browser could not be opened.",
        )
    })
}
pub use policy::{ExclusionKind, SystemFolders};
pub use scanner::{LookAround, Surroundings};
pub use settings::is_valid as is_setting;
pub use tables::{TableExport, TableList, TablePart, TableView};
pub use texts::{CANCELLED, DocumentReader, NOT_AVAILABLE};
pub use transcript::{Recording, Spoken};
pub use types::*;
pub use versions::{VersionGroup, VersionMember, VersionNote};

/// The name shown to people. The one place in the Rust code where it is written.
pub const PRODUCT_NAME: &str = "Neofile";
