//! Linux: inotify, which watches single folders, so every folder gets a watch of its own.

use crate::{Ended, Ignore, Report};
use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, Reader, WatchFlags};
use rustix::io::Errno;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Events in one round.
const ROUND: usize = 4096;

struct Stop {
    asked: AtomicBool,
    wake: OwnedFd,
}

struct Guard(Arc<Stop>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.asked.store(true, Ordering::Relaxed);
        // It can only fail when the thread is about to wake up anyway.
        let _ = rustix::io::write(&self.0.wake, &1_u64.to_ne_bytes());
    }
}

pub fn start(folder: &Path, ignore: &Ignore, report: Report) -> Box<dyn Send> {
    let (Ok(wake), Ok(events)) = (
        eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK),
        inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK),
    ) else {
        report.ended(Ended::TooMany);
        return Box::new(());
    };
    let stop = Arc::new(Stop {
        asked: AtomicBool::new(false),
        wake,
    });
    let mut watch = Watch {
        top: folder.to_owned(),
        ignore: ignore.clone(),
        stop: stop.clone(),
        events,
        folders: HashMap::new(),
    };
    // When no thread can be started, the report is dropped, which says so.
    let _ = std::thread::Builder::new()
        .name("watch".into())
        .spawn(move || {
            if let Err(why) = watch.run(&report) {
                report.ended(why);
            }
        });
    Box::new(Guard(stop))
}

struct Watch {
    top: PathBuf,
    ignore: Ignore,
    stop: Arc<Stop>,
    events: OwnedFd,
    folders: HashMap<i32, PathBuf>,
}

/// What one round of events asks for.
#[derive(Default)]
struct Round {
    changed: bool,
    overflow: bool,
    new_folders: Vec<PathBuf>,
}

impl Watch {
    fn run(&mut self, report: &Report) -> Result<(), Ended> {
        if on_a_network(&self.top) {
            return Err(Ended::NotSupported);
        }
        self.add(self.top.clone())?;
        if !self.folders.values().any(|folder| *folder == self.top) {
            return Err(Ended::Gone);
        }
        report.ready();
        let mut buffer = [MaybeUninit::uninit(); 16 << 10];
        while self.wait()? {
            let mut round = Round::default();
            self.read(&mut buffer, &mut round)?;
            if round.overflow {
                // Any folder may be new or somewhere else now.
                self.add(self.top.clone())?;
            }
            for folder in round.new_folders {
                self.add(folder)?;
            }
            // Only now: whatever was put into a new folder before it was watched is seen by the scan that
            // this leads to.
            if round.changed || round.overflow {
                report.changed();
            }
        }
        Ok(())
    }

    /// `false` when it should stop.
    fn wait(&self) -> Result<bool, Ended> {
        let mut both = [
            PollFd::new(&self.events, PollFlags::IN),
            PollFd::new(&self.stop.wake, PollFlags::IN),
        ];
        match poll(&mut both, None) {
            Ok(_) | Err(Errno::INTR) => Ok(!self.stop.asked.load(Ordering::Relaxed)),
            Err(_) => Err(Ended::Failed),
        }
    }

    /// Reads what is there now.
    fn read(&mut self, buffer: &mut [MaybeUninit<u8>], round: &mut Round) -> Result<(), Ended> {
        let mut moved_away = Vec::new();
        {
            let mut reader = Reader::new(&self.events, buffer);
            let mut count = 0;
            loop {
                // A folder that never rests must not hold up the report. Stops only between two reads, so
                // that no event is thrown away.
                if count >= ROUND && reader.is_buffer_empty() {
                    break;
                }
                count += 1;
                let event = match reader.next() {
                    Ok(event) => event,
                    Err(Errno::INTR) => continue,
                    Err(Errno::WOULDBLOCK) => break,
                    Err(_) => return Err(Ended::Failed),
                };
                let flags = event.events();
                if flags.contains(ReadFlags::QUEUE_OVERFLOW) {
                    round.overflow = true;
                    continue;
                }
                if flags.contains(ReadFlags::IGNORED) {
                    self.folders.remove(&event.wd());
                    continue;
                }
                // Events that were already on their way when the watch was removed.
                let Some(folder) = self.folders.get(&event.wd()) else {
                    continue;
                };
                let own = ReadFlags::DELETE_SELF | ReadFlags::MOVE_SELF | ReadFlags::UNMOUNT;
                if flags.intersects(own) {
                    if *folder == self.top {
                        return Err(Ended::Gone);
                    }
                    // Its parent tells the same. A drive that is no longer mounted below it does not.
                    round.changed |= flags.contains(ReadFlags::UNMOUNT);
                    continue;
                }
                let is_folder = flags.contains(ReadFlags::ISDIR);
                let path = match event.file_name() {
                    Some(name) => folder.join(OsStr::from_bytes(name.to_bytes())),
                    None => folder.clone(),
                };
                if is_folder && flags.contains(ReadFlags::MOVED_FROM) {
                    // A watch stays with its folder, wherever that goes. If it stays below the watched
                    // folder, the event for its new place adds it again.
                    let below: Vec<i32> = self
                        .folders
                        .iter()
                        .filter(|(_, folder)| folder.starts_with(&path))
                        .map(|(watch, _)| *watch)
                        .collect();
                    for watch in below {
                        self.folders.remove(&watch);
                        moved_away.push(watch);
                    }
                }
                if self.ignore.covers(&self.top, &path, || Some(is_folder)) {
                    continue;
                }
                round.changed = true;
                if is_folder && flags.intersects(ReadFlags::CREATE | ReadFlags::MOVED_TO) {
                    round.new_folders.push(path);
                }
            }
        }
        for watch in moved_away {
            // Fails when the folder is gone by now, which is just as good.
            let _ = inotify::remove_watch(&self.events, watch);
        }
        Ok(())
    }

    /// Watches a folder and every folder below it. Links are not followed.
    fn add(&mut self, folder: PathBuf) -> Result<(), Ended> {
        let flags = WatchFlags::ATTRIB
            | WatchFlags::CLOSE_WRITE
            | WatchFlags::CREATE
            | WatchFlags::DELETE
            | WatchFlags::MOVED_FROM
            | WatchFlags::MOVED_TO
            | WatchFlags::DELETE_SELF
            | WatchFlags::MOVE_SELF
            | WatchFlags::DONT_FOLLOW
            | WatchFlags::EXCL_UNLINK
            | WatchFlags::ONLYDIR;
        let mut waiting = vec![folder];
        while let Some(folder) = waiting.pop() {
            if self.stop.asked.load(Ordering::Relaxed) {
                return Ok(());
            }
            match inotify::add_watch(&self.events, &folder, flags) {
                Ok(watch) => self.folders.insert(watch, folder.clone()),
                Err(Errno::NOSPC | Errno::NOMEM) => return Err(Ended::TooMany),
                // Gone again, or not readable. A scan reports the second.
                Err(_) => continue,
            };
            // After the watch, so that a folder made in between is met here or reported.
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    let path = entry.path();
                    if !self.ignore.covers(&self.top, &path, || Some(true)) {
                        waiting.push(path);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Changes made by other computers are not reported there.
fn on_a_network(folder: &Path) -> bool {
    // NFS, SMB, CIFS, SMB2, FUSE (such as sshfs), 9P, AFS, Ceph.
    const REMOTE: [u32; 8] = [
        0x6969,
        0x517b,
        0xff53_4d42,
        0xfe53_4d42,
        0x6573_5546,
        0x0102_1997,
        0x5346_414f,
        0x00c3_6400,
    ];
    rustix::fs::statfs(folder).is_ok_and(|found| REMOTE.contains(&(found.f_type as u32)))
}
