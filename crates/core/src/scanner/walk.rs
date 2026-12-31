//! Lists folders. Reads names and metadata only, and never follows a link.

use super::{Control, Item, Keep, Message, lock};
use crate::platform::{self, Entry, Kind, Listed, Name};
use crate::policy::Policy;
use crossbeam_channel::Sender;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex};

/// A very large folder is sent in parts of this many files.
const BATCH: usize = 512;

struct Folder {
    token: u32,
    parent: Option<u32>,
    full: PathBuf,
    /// Relative to the root.
    path: Name,
}

struct Pending {
    folders: Vec<Folder>,
    /// Threads that are listing a folder and may still add more.
    busy: usize,
}

pub struct Walk {
    pending: Mutex<Pending>,
    changed: Condvar,
    next_token: AtomicU32,
}

/// The scan is stopping, or the writer has gone.
struct Stop;

impl Walk {
    pub fn new(root: PathBuf) -> Self {
        let first = Folder {
            token: 0,
            parent: None,
            full: root,
            path: Name {
                text: String::new(),
                raw: None,
            },
        };
        Self {
            pending: Mutex::new(Pending {
                folders: vec![first],
                busy: 0,
            }),
            changed: Condvar::new(),
            next_token: AtomicU32::new(1),
        }
    }

    pub fn work(&self, policy: &Policy, control: &Control, sender: &Sender<Message>) {
        while let Some(folder) = self.next() {
            // Tells the others even if listing panics, so none of them waits for ever.
            let _done = Done(self);
            if !control.may_continue() || self.list(&folder, policy, control, sender).is_err() {
                lock(&self.pending).folders.clear();
                control.ask(super::Wish::Interrupt);
                return;
            }
        }
    }

    fn next(&self) -> Option<Folder> {
        let mut pending = lock(&self.pending);
        loop {
            if let Some(folder) = pending.folders.pop() {
                pending.busy += 1;
                return Some(folder);
            }
            if pending.busy == 0 {
                return None;
            }
            pending = self
                .changed
                .wait(pending)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn list(
        &self,
        folder: &Folder,
        policy: &Policy,
        control: &Control,
        sender: &Sender<Message>,
    ) -> Result<(), Stop> {
        let send = |message| sender.send(message).map_err(|_| Stop);
        let token = folder.token;
        folder.path.text.clone_into(&mut lock(&control.folder));

        let mut begun = false;
        let mut items = Vec::new();
        let mut children = Vec::new();
        let mut outcome = Ok(());
        let begin = Message::Begin {
            token,
            parent: folder.parent,
            path: folder.path.clone(),
        };
        let mut begin = Some(begin);

        let listed = platform::list_folder(&folder.full, &mut |found| {
            outcome = (|| {
                if control.stopping() {
                    return Err(Stop);
                }
                if let Some(begin) = begin.take() {
                    begun = true;
                    send(begin)?;
                }
                match found {
                    Listed::Entry(entry) => {
                        self.sort(entry, folder, policy, &mut items, &mut children, &send)?;
                    }
                    Listed::Failed(name, error) => {
                        let name = Name::new(&name);
                        send(Message::Skipped {
                            path: folder.path.join(&name),
                            reason: reason(&error),
                            keep: Keep::File { token, name },
                        })?;
                    }
                }
                if items.len() >= BATCH {
                    send(Message::Files {
                        token,
                        items: std::mem::take(&mut items),
                    })?;
                }
                Ok(())
            })();
            outcome.is_ok()
        });
        outcome?;

        match listed {
            Ok(()) => {
                // An empty folder never called back.
                if let Some(begin) = begin.take() {
                    begun = true;
                    send(begin)?;
                }
            }
            Err(error) => send(Message::Skipped {
                path: folder.path.clone(),
                reason: reason(&error),
                keep: Keep::Folder(folder.path.clone()),
            })?,
        }
        if begun {
            send(Message::Files { token, items })?;
            send(Message::End { token })?;
        }
        // Only now, so that the writer always meets a folder before anything inside it.
        lock(&self.pending).folders.append(&mut children);
        self.changed.notify_all();
        Ok(())
    }

    fn sort(
        &self,
        entry: Entry,
        folder: &Folder,
        policy: &Policy,
        items: &mut Vec<Item>,
        children: &mut Vec<Folder>,
        send: &dyn Fn(Message) -> Result<(), Stop>,
    ) -> Result<(), Stop> {
        let extension = extension(&entry);
        if policy.skips(&entry, &extension, &folder.full) {
            return Ok(());
        }
        let name = Name::new(&entry.name);
        match entry.kind {
            Kind::File => items.push(Item {
                name,
                extension,
                size: entry.size,
                modified_ns: entry.modified_ns,
                created_ns: entry.created_ns,
                attributes: entry.attributes,
                file_id: entry.file_id,
            }),
            Kind::Folder if platform::is_cloud_only_folder(entry.attributes) => {
                let path = folder.path.join(&name);
                send(Message::Skipped {
                    path: path.clone(),
                    reason: "cloud_only",
                    keep: Keep::Folder(path),
                })?;
            }
            Kind::Folder => children.push(Folder {
                token: self.next_token.fetch_add(1, Ordering::Relaxed),
                parent: Some(folder.token),
                full: folder.full.join(&entry.name),
                path: folder.path.join(&name),
            }),
            Kind::Link => send(Message::Skipped {
                path: folder.path.join(&name),
                reason: "link_skipped",
                keep: Keep::Nothing,
            })?,
            Kind::Other => {}
        }
        Ok(())
    }
}

struct Done<'a>(&'a Walk);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        lock(&self.0.pending).busy -= 1;
        self.0.changed.notify_all();
    }
}

fn extension(entry: &Entry) -> String {
    Path::new(&entry.name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn reason(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "permission_denied",
        io::ErrorKind::NotFound => "not_found",
        _ if platform::is_in_use(error) => "in_use",
        _ => "unreadable",
    }
}
