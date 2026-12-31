//! Notices changes in the folders a person chose to watch (ADV-01), and remembers where files were (ADV-02).
//!
//! What the system reports only ever leads to an ordinary scan of that folder, which compares it with the
//! index. So a report that is wrong, late or missing cannot put anything wrong into the index. A scan is
//! also due whenever watching starts, which is how nothing is missed while the app was closed.
//!
//! This crate opens no file, changes no file and has no network code. Nothing is watched until the app
//! asks for it.

mod ignore;
#[cfg(target_os = "linux")]
mod linux;
mod trail;
mod watcher;
#[cfg(windows)]
mod windows;

pub use ignore::Ignore;
pub use trail::{Answer, Evidence, Match, Now, TRAIL_SQL, clear, forget, tidy, where_is};
pub use watcher::{Bell, CheckEnd, Ended, Report, Source, Status, Timing, Watcher};

use std::path::Path;

/// What the operating system offers: `ReadDirectoryChangesW` on Windows and inotify on Linux.
pub struct System;

impl Source for System {
    fn start(&self, folder: &Path, ignore: &Ignore, report: Report) -> Box<dyn Send> {
        #[cfg(target_os = "linux")]
        return linux::start(folder, ignore, report);
        #[cfg(windows)]
        return windows::start(folder, ignore, report);
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (folder, ignore);
            report.ended(Ended::NotSupported);
            Box::new(())
        }
    }
}
