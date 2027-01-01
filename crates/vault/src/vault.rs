//! The vault's folder, its list of files, and what can be done with them.

use crate::files::{self, PART};
use crate::keys::{self, Cost, Header, Key, Secret};
use crate::seal::{self, NONCE};
use crate::{Problem, Result, step};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use zeroize::{Zeroize, Zeroizing};

const HEADERS: [&str; 2] = ["vault.key", "vault.key2"];
const LIST_MARK: &[u8; 8] = b"NFVLIST\x01";
const LOCK: &str = "in-use";
const TAKING: &str = "taking-out";
const NOTE: &str = "Read me.txt";
const NOTE_TEXT: &str = "This folder is an encrypted vault made by Nearfold.\r\n\r\n\
    The files in it can only be read in Nearfold, with your password or your recovery key.\r\n\
    Deleting this folder deletes the files in it. Copying it as a backup is safe.\r\n";
const MOST_LIST: u64 = 256 << 20;
const ENDING: &str = "sealed";

/// A file in the vault. Everything here is only in the encrypted list.
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    /// Also the name of the encrypted file, and says nothing about it.
    pub id: String,
    pub name: String,
    /// Where it was, as text to show.
    pub from: String,
    pub size: u64,
    pub modified_ms: Option<i64>,
    pub added_ms: i64,
    /// BLAKE3 of the contents, to compare with the original.
    pub hash: [u8; 32],
    key: [u8; 32],
}

/// Leaves the name and the key out.
impl std::fmt::Debug for Item {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Item({})", self.id)
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct List {
    /// The person has shown that they wrote the recovery key down.
    confirmed: bool,
    items: Vec<Item>,
}

/// An unlocked vault. Dropping it locks it.
pub struct Vault {
    folder: PathBuf,
    header: Header,
    key: Key,
    list: List,
    number: u64,
    /// A newer list was there and could not be read, so some files may be missing here.
    older: bool,
    /// Held as long as the vault is open.
    _lock: File,
}

/// Leaves everything out but the number of files.
impl std::fmt::Debug for Vault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Vault({} files)", self.list.items.len())
    }
}

/// Whether the folder holds a vault, without opening it.
pub fn is_vault(folder: &Path) -> bool {
    HEADERS.iter().any(|name| folder.join(name).is_file())
}

/// Checks a password or a recovery key against a header from [`Vault::header`].
pub fn opens(header: &[u8], secret: Secret<'_>) -> Result<()> {
    Header::from_bytes(header)?.open(secret).map(drop)
}

/// A header that belongs to no vault, for a lock screen with its own password: [`opens`] checks the two secrets against
/// it. Also returns the recovery key, which is kept nowhere. The key inside protects nothing and is dropped.
pub fn new_lock(password: &str, cost: Cost) -> Result<(Vec<u8>, Zeroizing<String>)> {
    let (header, _, shown) = Header::with_least(password, keys::MIN_LOCK_PASSWORD, cost)?;
    Ok((header.to_bytes(), shown))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}

fn hold(folder: &Path) -> Result<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(LOCK))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(Problem::InUse),
        Err(fs::TryLockError::Error(error)) => Err(error.into()),
    }
}

impl Vault {
    /// Makes a vault in a folder that does not exist yet. Also returns the recovery key, which is kept nowhere.
    pub fn create(folder: &Path, password: &str, cost: Cost) -> Result<(Self, Zeroizing<String>)> {
        // Before anything is on the disk.
        let (header, key, shown) = Header::new(password, cost)?;
        match fs::create_dir(folder) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(Problem::Taken);
            }
            Err(error) => return Err(error.into()),
        }
        let mut vault = Self {
            _lock: hold(folder)?,
            folder: folder.to_owned(),
            header,
            key,
            list: List::default(),
            number: 0,
            older: false,
        };
        vault.write_list()?;
        files::replace(&folder.join(NOTE), NOTE_TEXT.as_bytes())?;
        // Last, because the header makes it a vault.
        vault.write_header()?;
        Ok((vault, shown))
    }

    /// Opens a vault, and clears away what a crash left unfinished.
    pub fn unlock(folder: &Path, secret: Secret<'_>) -> Result<Self> {
        if !folder.is_dir() {
            return Err(Problem::NotFound);
        }
        let mut found: Vec<Header> = Vec::new();
        let mut problem = Problem::NotAVault;
        for name in HEADERS {
            match files::read(&folder.join(name), keys::HEADER as u64)
                .and_then(|bytes| Header::from_bytes(&bytes))
            {
                Ok(header) => found.push(header),
                Err(Problem::NotFound) => {}
                Err(other) => problem = other,
            }
        }
        let same = found.len() == 2 && found[0].number == found[1].number;
        let header = found
            .into_iter()
            .max_by_key(|header| header.number)
            .ok_or(problem)?;
        let key = header.open(secret)?;
        let lock = hold(folder)?;
        let (number, list, older) = newest_list(folder, &header, &key)?;
        let vault = Self {
            folder: folder.to_owned(),
            header,
            key,
            list,
            number,
            older,
            _lock: lock,
        };
        // A change of the password stopped between the two copies: the old password must end everywhere.
        if !same {
            vault.write_header()?;
        }
        vault.finish_taking();
        for entry in fs::read_dir(folder)?.flatten() {
            if entry.path().extension().is_some_and(|end| end == PART) {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(vault)
    }

    pub fn items(&self) -> &[Item] {
        &self.list.items
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the encrypted file is there. A half-copied vault opens with what it has.
    pub fn is_there(&self, item: &Item) -> bool {
        self.blob(&item.id).is_file()
    }

    /// A newer list of files could not be read, so this one may lack some.
    pub fn is_older(&self) -> bool {
        self.older
    }

    /// The header, to check the two secrets with [`opens`] while the vault is locked or its drive is away. It is
    /// as safe to keep as the vault itself.
    pub fn header(&self) -> Vec<u8> {
        self.header.to_bytes()
    }

    pub fn is_confirmed(&self) -> bool {
        self.list.confirmed
    }

    /// The person typed part of the recovery key back.
    pub fn confirm(&mut self) -> Result<()> {
        self.changed(|list| list.confirmed = true)
    }

    /// Changes one small header, not the files. Old copies of the vault still open with the old password.
    pub fn set_password(&mut self, password: &str) -> Result<()> {
        let mut header = self.header.clone();
        header.set_password(&self.key, password)?;
        self.header = header;
        self.write_header()
    }

    /// Makes a new recovery key and ends the old one. Shown once, like the first.
    pub fn new_recovery_key(&mut self) -> Result<Zeroizing<String>> {
        self.changed(|list| list.confirmed = false)?;
        let mut header = self.header.clone();
        let shown = header.set_recovery(&self.key)?;
        self.header = header;
        self.write_header()?;
        Ok(shown)
    }

    /// Puts an encrypted copy of a file in. It is read back and compared before it counts. The original stays.
    /// `progress` gets the bytes done, of twice the size.
    pub fn add(
        &mut self,
        original: &mut File,
        name: &str,
        from: &str,
        modified_ms: Option<i64>,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u64),
    ) -> Result<Item> {
        let id: String = keys::random::<16>()?
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let key = keys::new_key()?;
        let about = self.about(&id);
        let place = self.blob(&id);
        let part = place.with_added_extension(PART);
        original.rewind()?;
        let made = (|| {
            let mut file = files::create(&part)?;
            let (size, hash) = {
                let mut out = BufWriter::new(&mut file);
                let done =
                    seal::close_file(&key, &about, original, &mut out, cancel, &mut progress)?;
                out.flush()?;
                done
            };
            file.sync_all()?;
            step();
            // Read back, from the disk as far as the system allows.
            file.rewind()?;
            let mut read = 0;
            seal::open_file(
                &key,
                &about,
                &mut BufReader::new(&mut file),
                hash.as_bytes(),
                cancel,
                &mut |piece| {
                    read += piece.len() as u64;
                    progress(size + read);
                    Ok(true)
                },
            )?;
            if read != size {
                return Err(Problem::Damaged);
            }
            // And the original once more: a program could have changed it meanwhile.
            original.rewind()?;
            let mut again = blake3::Hasher::new();
            again.update_reader(&mut *original)?;
            if again.finalize() != hash {
                return Err(Problem::Changed);
            }
            drop(file);
            step();
            fs::rename(&part, &place)?;
            files::flush_folder(&self.folder)?;
            step();
            Ok((size, hash))
        })();
        let (size, hash) = match made {
            Ok(made) => made,
            Err(problem) => {
                let _ = fs::remove_file(&part);
                return Err(problem);
            }
        };
        let item = Item {
            id,
            name: name.to_owned(),
            from: from.to_owned(),
            size,
            modified_ms,
            added_ms: now_ms(),
            hash: *hash.as_bytes(),
            key: *key,
        };
        let kept = item.clone();
        if let Err(problem) = self.changed(|list| list.items.push(kept)) {
            let _ = fs::remove_file(&place);
            return Err(problem);
        }
        Ok(item)
    }

    /// Hands over the contents piece by piece, each checked. `sink` says whether it wants more.
    pub fn read(
        &self,
        id: &str,
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(&[u8]) -> Result<bool>,
    ) -> Result<()> {
        let item = self.item(id)?;
        let mut file = BufReader::new(File::open(self.blob(id))?);
        seal::open_file(
            &item.key,
            &self.about(id),
            &mut file,
            &item.hash,
            cancel,
            sink,
        )
    }

    /// Writes a copy that is not encrypted into a folder, and never replaces a file. The vault keeps its own.
    pub fn take_out(
        &self,
        id: &str,
        folder: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u64),
    ) -> Result<PathBuf> {
        let item = self.item(id)?;
        let random: String = keys::random::<8>()?
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let part = folder.join(format!(".nearfold-{random}.{PART}"));
        // Noted before anything readable is written, so that a crash leaves no half of it behind for good.
        self.note_taking(&part)?;
        step();
        let taken = (|| {
            let mut file = files::create(&part)?;
            let mut done = 0;
            self.read(id, cancel, &mut |piece| {
                file.write_all(piece)?;
                step();
                done += piece.len() as u64;
                progress(done);
                Ok(true)
            })?;
            if done != item.size {
                return Err(Problem::Damaged);
            }
            if let Some(time) = item.modified_ms.and_then(|ms| u64::try_from(ms).ok()) {
                // Not every drive can keep it.
                let _ = file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_millis(time));
            }
            file.sync_all()?;
            drop(file);
            step();
            let place = files::name(&part, folder, &item.name)?;
            step();
            files::flush_folder(folder)?;
            Ok(place)
        })();
        if taken.is_err() {
            let _ = fs::remove_file(&part);
        }
        let _ = fs::remove_file(self.folder.join(TAKING));
        taken
    }

    /// Removes a file from the vault for good. The caller asked the person first.
    pub fn remove(&mut self, id: &str) -> Result<()> {
        self.item(id)?;
        self.changed(|list| list.items.retain(|item| item.id != id))?;
        step();
        // No list names it any more, so a crash here costs only space.
        match fs::remove_file(self.blob(id)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    fn item(&self, id: &str) -> Result<&Item> {
        self.list
            .items
            .iter()
            .find(|item| item.id == id)
            .ok_or(Problem::NotFound)
    }

    fn blob(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.{ENDING}"))
    }

    /// Ties a file to its vault and its place in the list, so that two cannot be swapped.
    fn about(&self, id: &str) -> Vec<u8> {
        [self.header.vault.as_slice(), id.as_bytes()].concat()
    }

    fn changed(&mut self, change: impl FnOnce(&mut List)) -> Result<()> {
        let mut list = self.list.clone();
        change(&mut list);
        let old = std::mem::replace(&mut self.list, list);
        let written = self.write_list();
        if written.is_err() {
            self.list = old;
        }
        written
    }

    /// Writes the list under the next number, and keeps the one before.
    fn write_list(&mut self) -> Result<()> {
        // Never the number of a list that is there but could not be read.
        let newest = lists(&self.folder)?.first().copied().unwrap_or(0);
        let number = self.number.max(newest) + 1;
        let plain = Zeroizing::new(serde_json::to_vec(&self.list).map_err(|_| Problem::Damaged)?);
        let nonce: [u8; NONCE] = keys::random()?;
        let sealed = seal::close(
            &self.key,
            &nonce,
            &plain,
            &list_about(&self.header.vault, number),
        );
        let bytes = [LIST_MARK.as_slice(), &nonce, &sealed].concat();
        files::replace(&self.folder.join(list_name(number)), &bytes)?;
        let before = self.number;
        self.number = number;
        // One that could not be read is kept too: a better program may still read it.
        if !self.older {
            for old in lists(&self.folder)? {
                if old < before {
                    let _ = fs::remove_file(self.folder.join(list_name(old)));
                }
            }
        }
        Ok(())
    }

    fn write_header(&self) -> Result<()> {
        let bytes = self.header.to_bytes();
        for name in HEADERS {
            files::replace(&self.folder.join(name), &bytes)?;
            step();
        }
        Ok(())
    }

    /// Notes, encrypted, where something readable is being written.
    fn note_taking(&self, place: &Path) -> Result<()> {
        let nonce: [u8; NONCE] = keys::random()?;
        let place = place.as_os_str().as_encoded_bytes();
        let sealed = seal::close(&self.key, &nonce, place, &self.about(TAKING));
        files::replace(
            &self.folder.join(TAKING),
            &[nonce.as_slice(), &sealed].concat(),
        )
    }

    /// Clears away what a crash left while a copy was taken out: only the hidden file with the unfinished copy.
    fn finish_taking(&self) {
        let journal = self.folder.join(TAKING);
        let Ok(bytes) = files::read(&journal, 1 << 20) else {
            return;
        };
        let place = bytes
            .split_at_checked(NONCE)
            .and_then(|(nonce, sealed)| {
                seal::open(&self.key, nonce, sealed, &self.about(TAKING)).ok()
            })
            .and_then(path_of);
        if let Some(place) = place {
            let _ = fs::remove_file(place);
        }
        let _ = fs::remove_file(journal);
    }
}

#[cfg(unix)]
fn path_of(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(std::ffi::OsString::from_vec(bytes).into())
}

/// A folder with a name that is no valid text is left alone.
#[cfg(not(unix))]
fn path_of(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

fn list_name(number: u64) -> String {
    format!("list-{number:010}")
}

fn list_about(vault: &[u8; 16], number: u64) -> Vec<u8> {
    [LIST_MARK.as_slice(), vault, &number.to_le_bytes()].concat()
}

/// The numbers of the lists that are there, the newest first.
fn lists(folder: &Path) -> Result<Vec<u64>> {
    let mut numbers: Vec<u64> = fs::read_dir(folder)?
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()?
                .strip_prefix("list-")?
                .parse()
                .ok()
        })
        .collect();
    numbers.sort_unstable_by(|one, other| other.cmp(one));
    Ok(numbers)
}

/// The newest list that is complete, and whether a newer one is there that is not.
fn newest_list(folder: &Path, header: &Header, key: &Key) -> Result<(u64, List, bool)> {
    let mut older = false;
    for number in lists(folder)? {
        let list = files::read(&folder.join(list_name(number)), MOST_LIST).and_then(|bytes| {
            let sealed = bytes.strip_prefix(LIST_MARK).ok_or(Problem::Damaged)?;
            let (nonce, sealed) = sealed.split_at_checked(NONCE).ok_or(Problem::Damaged)?;
            let plain = Zeroizing::new(seal::open(
                key,
                nonce,
                sealed,
                &list_about(&header.vault, number),
            )?);
            serde_json::from_slice::<List>(&plain).map_err(|_| Problem::Damaged)
        });
        match list {
            Ok(list) => return Ok((number, list, older)),
            Err(_) => older = true,
        }
    }
    Err(Problem::Damaged)
}

/// The contents as text, if they are plain text. In memory only.
impl Vault {
    pub fn read_text(&self, id: &str, most: usize) -> Result<Option<Zeroizing<String>>> {
        let mut bytes = Zeroizing::new(Vec::new());
        let never = AtomicBool::new(false);
        self.read(id, &never, &mut |piece| {
            let left = most - bytes.len();
            bytes.extend_from_slice(&piece[..piece.len().min(left)]);
            if bytes.contains(&0) {
                never.store(true, Ordering::Relaxed);
            }
            Ok(bytes.len() < most)
        })
        .or_else(|problem| {
            if problem == Problem::Cancelled {
                Ok(())
            } else {
                Err(problem)
            }
        })?;
        if bytes.contains(&0) {
            return Ok(None);
        }
        let end = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            // A letter that was cut at the limit.
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => return Ok(None),
        };
        Ok(std::str::from_utf8(&bytes[..end])
            .ok()
            .map(|text| Zeroizing::new(text.to_owned())))
    }
}
