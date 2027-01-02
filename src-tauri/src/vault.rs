//! The encrypted vault and the lock of the app (ADV-05), between `neofile-vault` and the commands.
//!
//! The vault has its own folder, where the person made it. Neofile keeps two small files beside its index:
//! `vault.json` with the place of that folder, and `app-lock.json` while the lock of the app is on. The lock has its
//! own password, needs no vault, and keeps people out of the window. It encrypts nothing, and the interface says so.

use neofile_core::{Engine, Error, ErrorCode, Result};
use neofile_vault::{Cost, Problem, Secret, Vault, is_vault, new_lock, opens};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

const FOLDER: &str = "Neofile vault";
const LOCK_FILE: &str = "app-lock.json";
/// Minutes that can be chosen. 0 is never.
const IDLE: [u32; 5] = [0, 5, 10, 30, 60];
const MOST_FILES: usize = 500;
const MOST_TEXT: usize = 1 << 20;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    folder: Option<PathBuf>,
    idle_minutes: u32,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            folder: None,
            idle_minutes: 10,
        }
    }
}

/// A header that can tell whether a password is right and nothing else.
#[derive(Default, Serialize, Deserialize)]
struct AppLock {
    header: Vec<u8>,
    /// Made from a password of its own. Before 2027 it was always the header of the vault.
    #[serde(default)]
    own: bool,
    /// Windows Hello opens it too.
    #[serde(default)]
    hello: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VaultState {
    None,
    /// The folder is not there, such as on a drive that is not plugged in.
    Missing,
    Locked,
    Open,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItem {
    pub id: String,
    pub name: String,
    pub from: String,
    pub size: u64,
    pub added_ms: i64,
    /// False when its encrypted file is not in the folder, as in a half-copied vault.
    pub there: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultWork {
    pub name: String,
    pub number: usize,
    pub count: usize,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultView {
    pub state: VaultState,
    pub folder: Option<String>,
    /// The person has shown that they wrote the recovery key down.
    pub confirmed: bool,
    /// The newest list of files could not be read, so some may be missing here.
    pub older: bool,
    pub items: Vec<VaultItem>,
    pub work: Option<VaultWork>,
    pub idle_minutes: u32,
    pub app_lock: bool,
    /// The lock of the app opens with this vault's password, as it did before it had its own.
    pub shares_password: bool,
    pub app_hello: bool,
}

/// What the window needs to know before anything else.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockView {
    pub locked: bool,
    /// Worth asking again, because it can lock by itself.
    pub on: bool,
    /// The person allowed Windows Hello to open it.
    pub hello: bool,
    pub shares_password: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub file_id: i64,
    pub item_id: String,
    pub name: String,
    pub path: String,
    pub synced: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotAdded {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddReport {
    pub added: Vec<Added>,
    pub failed: Vec<NotAdded>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultText {
    /// None when it is no plain text.
    pub text: Option<String>,
    pub cut: bool,
}

/// What can be read while a long piece of work holds the vault.
#[derive(Default)]
struct View {
    kept: Kept,
    open: bool,
    confirmed: bool,
    older: bool,
    items: Vec<VaultItem>,
    work: Option<VaultWork>,
}

pub struct Vaults {
    data: PathBuf,
    cost: Cost,
    vault: Mutex<Option<Vault>>,
    view: Mutex<View>,
    lock: Mutex<Option<AppLock>>,
    locked: AtomicBool,
    cancel: AtomicBool,
    used: Mutex<SystemTime>,
    /// Lock when the PC is locked, and whether it was at the last look.
    with_pc: AtomicBool,
    pc_was_locked: AtomicBool,
}

fn hold<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn invalid(text: &str) -> Error {
    Error::new(ErrorCode::InvalidInput, text)
}

fn why(problem: Problem) -> Error {
    let (code, text) = match problem {
        Problem::WrongSecret => (
            ErrorCode::NotAllowed,
            "That does not open it. Check for typing mistakes.",
        ),
        Problem::WeakPassword => (
            ErrorCode::InvalidInput,
            "Use a password of 12 letters or more.",
        ),
        Problem::NotAVault => (ErrorCode::InvalidInput, "There is no vault in that folder."),
        Problem::TooNew => (
            ErrorCode::IndexTooNew,
            "A newer version of Neofile made this vault. It was left unchanged.",
        ),
        Problem::Damaged => (
            ErrorCode::Unavailable,
            "This part of the vault is damaged or incomplete. If you have a copy of the vault folder, use that.",
        ),
        Problem::NotFound => (ErrorCode::NotFound, "It is not there any more."),
        Problem::InUse => (
            ErrorCode::AlreadyRunning,
            "Another Neofile has this vault open.",
        ),
        Problem::Changed => (
            ErrorCode::Unavailable,
            "The file was changed while it was read, so it was not added.",
        ),
        Problem::Cancelled => (ErrorCode::Unavailable, "Stopped."),
        Problem::DiskFull => (
            ErrorCode::Unavailable,
            "There is not enough space on that drive.",
        ),
        Problem::Taken => (
            ErrorCode::InvalidInput,
            "There is already something with that name.",
        ),
        Problem::File(std::io::ErrorKind::PermissionDenied) => (
            ErrorCode::PermissionDenied,
            "The system does not allow writing there.",
        ),
        Problem::File(_) => (
            ErrorCode::Unavailable,
            "The drive could not be read or written.",
        ),
    };
    Error::new(code, text)
}

fn vault_locked() -> Error {
    Error::new(
        ErrorCode::NotAllowed,
        "The vault is locked. Unlock it first.",
    )
}

pub fn app_locked() -> Error {
    Error::new(ErrorCode::Locked, "Neofile is locked.")
}

/// What a password field or a recovery key field sent.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SecretKind {
    Password,
    Recovery,
}

impl SecretKind {
    fn of(self, text: &str) -> Secret<'_> {
        match self {
            Self::Password => Secret::Password(text),
            Self::Recovery => Secret::Recovery(text),
        }
    }
}

impl AppLock {
    fn check(&self, kind: SecretKind, secret: &str) -> Result<()> {
        if self.header.is_empty() {
            return Err(Error::new(
                ErrorCode::Unavailable,
                "The lock file is damaged. Close Neofile and delete app-lock.json in its data folder. Your vault stays encrypted.",
            ));
        }
        opens(&self.header, kind.of(secret)).map_err(why)
    }
}

impl Vaults {
    pub fn new(data: &Path) -> Arc<Self> {
        Self::with_cost(data, Cost::default())
    }

    fn with_cost(data: &Path, cost: Cost) -> Arc<Self> {
        let kept: Kept = read(&data.join("vault.json")).unwrap_or_default();
        // A lock that cannot be read counts as on: it then opens with nothing, and the message says what to do.
        let file = data.join(LOCK_FILE);
        let lock = file
            .exists()
            .then(|| read::<AppLock>(&file).unwrap_or_default());
        Arc::new(Self {
            data: data.to_owned(),
            cost,
            vault: Mutex::new(None),
            view: Mutex::new(View {
                kept,
                ..View::default()
            }),
            locked: AtomicBool::new(lock.is_some()),
            lock: Mutex::new(lock),
            cancel: AtomicBool::new(false),
            used: Mutex::new(SystemTime::now()),
            with_pc: AtomicBool::new(false),
            pc_was_locked: AtomicBool::new(false),
        })
    }

    /// Locks by itself when nobody used the window for as long as was chosen.
    pub fn watch(self: &Arc<Self>) {
        let vaults = Arc::downgrade(self);
        std::thread::spawn(move || {
            while let Some(vaults) = vaults.upgrade() {
                vaults.lock_if_idle(SystemTime::now());
                let with_pc = vaults.with_pc.load(Ordering::Relaxed);
                if with_pc {
                    let locked = neofile_core::is_pc_locked();
                    vaults.pc_locked(locked);
                }
                drop(vaults);
                std::thread::sleep(Duration::from_secs(if with_pc { 2 } else { 10 }));
            }
        });
    }

    /// Whether to lock together with the PC.
    pub fn obey(&self, settings: &std::collections::BTreeMap<&'static str, String>) {
        let on = settings
            .get("privacy.lockWithWindows")
            .is_some_and(|value| value == "on");
        self.with_pc.store(on, Ordering::Relaxed);
    }

    /// Locks at the moment the PC is locked, not again and again while it is.
    fn pc_locked(&self, locked: bool) {
        if locked && !self.pc_was_locked.swap(locked, Ordering::Relaxed) {
            self.lock_all();
        } else {
            self.pc_was_locked.store(locked, Ordering::Relaxed);
        }
    }

    fn lock_all(&self) {
        self.lock_app();
        // Long work is finished first.
        if let Ok(mut vault) = self.vault.try_lock() {
            self.close(&mut vault);
        }
    }

    /// The clock on the wall, so that the time a laptop slept counts too.
    fn lock_if_idle(&self, now: SystemTime) {
        let minutes = hold(&self.view).kept.idle_minutes;
        let idle = now.duration_since(*hold(&self.used)).unwrap_or_default();
        if minutes == 0 || idle < Duration::from_secs(u64::from(minutes) * 60) {
            return;
        }
        self.lock_all();
    }

    /// Someone moved the mouse or typed in the window.
    pub fn used(&self) {
        *hold(&self.used) = SystemTime::now();
    }

    // The lock of the app

    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::Acquire)
    }

    pub fn lock_view(&self) -> LockView {
        let lock = hold(&self.lock);
        LockView {
            locked: self.is_locked(),
            on: lock.is_some(),
            hello: lock.as_ref().is_some_and(|lock| lock.hello),
            shares_password: lock.as_ref().is_some_and(|lock| !lock.own),
        }
    }

    pub fn lock_app(&self) {
        if hold(&self.lock).is_some() {
            self.locked.store(true, Ordering::Release);
        }
    }

    pub fn unlock_app(&self, kind: SecretKind, secret: &str) -> Result<()> {
        // One guess at a time.
        if let Some(lock) = &*hold(&self.lock) {
            lock.check(kind, secret)?;
        }
        self.let_in();
        Ok(())
    }

    /// `verify` asks Windows, which can take as long as the person does, so nothing is held meanwhile.
    pub fn unlock_with(&self, verify: impl FnOnce() -> Result<()>) -> Result<()> {
        if !self.lock_view().hello {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                "Windows Hello is not switched on for Neofile. Use your password.",
            ));
        }
        verify()?;
        self.let_in();
        Ok(())
    }

    fn let_in(&self) {
        self.used();
        self.locked.store(false, Ordering::Release);
    }

    /// Sets the password of the app, and turns the lock on. Returns a new recovery key, to show once. When there is a
    /// lock already, `old` has to open it: whoever finds the window open must not be able to take it over.
    pub fn set_app_password(&self, old: Option<(SecretKind, &str)>, new: &str) -> Result<String> {
        let mut lock = hold(&self.lock);
        if let Some(lock) = &*lock {
            let (kind, secret) = old.ok_or_else(|| why(Problem::WrongSecret))?;
            lock.check(kind, secret)?;
        }
        let (header, shown) = new_lock(new, self.cost).map_err(|problem| match problem {
            Problem::WeakPassword => invalid("Use a password of 8 letters or more."),
            problem => why(problem),
        })?;
        let hello = lock.as_ref().is_some_and(|lock| lock.hello);
        self.keep_lock(
            &mut lock,
            AppLock {
                header,
                own: true,
                hello,
            },
        )?;
        self.used();
        Ok(shown.to_string())
    }

    /// Turns the lock off. Asks for the secret for the same reason.
    pub fn remove_app_password(&self, kind: SecretKind, secret: &str) -> Result<()> {
        let mut lock = hold(&self.lock);
        if let Some(lock) = &*lock {
            lock.check(kind, secret)?;
        }
        match fs::remove_file(self.data.join(LOCK_FILE)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(why(error.into())),
            _ => {
                *lock = None;
                Ok(())
            }
        }
    }

    /// Whether Windows Hello may open the app too. Windows has checked the person before this is switched on.
    pub fn set_hello(&self, on: bool) -> Result<()> {
        let mut lock = hold(&self.lock);
        let Some(now) = &*lock else {
            return Err(invalid("Set a password first."));
        };
        let new = AppLock {
            header: now.header.clone(),
            own: now.own,
            hello: on,
        };
        self.keep_lock(&mut lock, new)
    }

    fn keep_lock(&self, lock: &mut Option<AppLock>, new: AppLock) -> Result<()> {
        write(&self.data.join(LOCK_FILE), &new)?;
        *lock = Some(new);
        Ok(())
    }

    /// After a new password or recovery key of the vault, a lock that shares them must open with that one.
    fn follow(&self, vault: &Vault) -> Result<()> {
        let mut lock = hold(&self.lock);
        let Some(AppLock {
            own: false, hello, ..
        }) = *lock
        else {
            return Ok(());
        };
        let new = AppLock {
            header: vault.header(),
            own: false,
            hello,
        };
        self.keep_lock(&mut lock, new)
    }

    // The vault

    pub fn view(&self) -> VaultView {
        let (app_lock, shares_password, app_hello) = match &*hold(&self.lock) {
            Some(lock) => (true, !lock.own, lock.hello),
            None => (false, false, false),
        };
        let view = hold(&self.view);
        let folder = view.kept.folder.as_deref();
        VaultView {
            state: match folder {
                _ if view.open => VaultState::Open,
                None => VaultState::None,
                Some(folder) if is_vault(folder) => VaultState::Locked,
                Some(_) => VaultState::Missing,
            },
            folder: folder.map(|folder| folder.display().to_string()),
            confirmed: view.confirmed,
            older: view.older,
            items: view.items.clone(),
            work: view.work.clone(),
            idle_minutes: view.kept.idle_minutes,
            app_lock,
            shares_password,
            app_hello,
        }
    }

    /// Makes a vault in a new folder inside the one that was picked. Returns the recovery key, to show once.
    pub fn create(&self, engine: &Engine, parent: &Path, password: &str) -> Result<String> {
        let mut held = hold(&self.vault);
        if held.is_some() {
            return Err(invalid("A vault is open already."));
        }
        for number in 1..100 {
            let folder = parent.join(if number == 1 {
                FOLDER.to_owned()
            } else {
                format!("{FOLDER} {number}")
            });
            match Vault::create(&folder, password, self.cost) {
                Ok((vault, shown)) => {
                    self.opened(engine, &mut held, vault)?;
                    return Ok(shown.to_string());
                }
                Err(Problem::Taken) => {}
                Err(problem) => return Err(why(problem)),
            }
        }
        Err(why(Problem::Taken))
    }

    /// Remembers where a vault is that was made before or copied here. It stays locked.
    pub fn choose(&self, folder: &Path) -> Result<()> {
        if !is_vault(folder) {
            return Err(why(Problem::NotAVault));
        }
        let mut held = hold(&self.vault);
        self.close(&mut held);
        self.keep(|kept| kept.folder = Some(folder.to_owned()))
    }

    /// Forgets where the vault is. Changes nothing in its folder.
    pub fn forget(&self) -> Result<()> {
        if hold(&self.lock).as_ref().is_some_and(|lock| !lock.own) {
            return Err(invalid(
                "Give Neofile its own password first, in Settings. It still uses the one of this vault.",
            ));
        }
        let mut held = hold(&self.vault);
        self.close(&mut held);
        self.keep(|kept| kept.folder = None)
    }

    pub fn unlock(&self, engine: &Engine, kind: SecretKind, secret: &str) -> Result<()> {
        let mut held = hold(&self.vault);
        if held.is_some() {
            return Ok(());
        }
        let folder = hold(&self.view).kept.folder.clone();
        let folder = folder.ok_or_else(|| why(Problem::NotFound))?;
        let vault = Vault::unlock(&folder, kind.of(secret)).map_err(why)?;
        self.opened(engine, &mut held, vault)
    }

    /// Stops work on it first.
    pub fn lock(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        let mut held = hold(&self.vault);
        self.close(&mut held);
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn opened(&self, engine: &Engine, held: &mut Option<Vault>, vault: Vault) -> Result<()> {
        let folder = vault.folder().to_owned();
        self.used();
        self.show(Some(&vault));
        *held = Some(vault);
        self.keep(|kept| kept.folder = Some(folder.clone()))?;
        // Encrypted files are nothing to find, and their names say nothing.
        let _ = engine.leave_out(&folder);
        Ok(())
    }

    fn close(&self, held: &mut Option<Vault>) {
        *held = None;
        self.show(None);
    }

    fn show(&self, vault: Option<&Vault>) {
        let mut view = hold(&self.view);
        view.open = vault.is_some();
        view.confirmed = vault.is_some_and(Vault::is_confirmed);
        view.older = vault.is_some_and(Vault::is_older);
        view.items = vault.map_or_else(Vec::new, |vault| {
            vault
                .items()
                .iter()
                .map(|item| VaultItem {
                    id: item.id.clone(),
                    name: item.name.clone(),
                    from: item.from.clone(),
                    size: item.size,
                    added_ms: item.added_ms,
                    there: vault.is_there(item),
                })
                .collect()
        });
    }

    fn keep(&self, change: impl FnOnce(&mut Kept)) -> Result<()> {
        let mut view = hold(&self.view);
        let mut kept = view.kept.clone();
        change(&mut kept);
        write(&self.data.join("vault.json"), &kept)?;
        view.kept = kept;
        Ok(())
    }

    fn with<T>(&self, action: impl FnOnce(&mut Vault) -> Result<T>) -> Result<T> {
        let mut held = hold(&self.vault);
        let vault = held.as_mut().ok_or_else(vault_locked)?;
        let done = action(vault);
        self.used();
        self.show(Some(vault));
        done
    }

    pub fn set_idle(&self, minutes: u32) -> Result<()> {
        if !IDLE.contains(&minutes) {
            return Err(invalid("Choose one of the times in the list."));
        }
        self.keep(|kept| kept.idle_minutes = minutes)
    }

    /// The person typed parts of the recovery key back. Nothing goes into the vault before that.
    pub fn confirm(&self, recovery: &str) -> Result<()> {
        self.with(|vault| {
            opens(&vault.header(), Secret::Recovery(recovery)).map_err(why)?;
            vault.confirm().map_err(why)
        })
    }

    /// Asks for the password or the recovery key again: whoever finds the vault open must not be able to take it over.
    pub fn set_password(&self, kind: SecretKind, secret: &str, new: &str) -> Result<()> {
        self.with(|vault| {
            opens(&vault.header(), kind.of(secret)).map_err(why)?;
            vault.set_password(new).map_err(why)?;
            self.follow(vault)
        })
    }

    pub fn new_recovery_key(&self, password: &str) -> Result<String> {
        self.with(|vault| {
            opens(&vault.header(), Secret::Password(password)).map_err(why)?;
            let shown = vault.new_recovery_key().map_err(why)?;
            self.follow(vault)?;
            Ok(shown.to_string())
        })
    }

    fn progress(&self, work: Option<VaultWork>) {
        hold(&self.view).work = work;
    }

    /// Runs long work with a name to show, and clears that whatever happens.
    fn working<T>(&self, action: impl FnOnce() -> T) -> T {
        let done = action();
        self.progress(None);
        done
    }

    /// Encrypts copies of listed files. The originals stay.
    pub fn add(&self, engine: &Engine, files: &[i64]) -> Result<AddReport> {
        if files.is_empty() || files.len() > MOST_FILES {
            return Err(invalid("Choose between 1 and 500 files."));
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.with(|vault| {
            if !vault.is_confirmed() {
                return Err(invalid("Write down the recovery key first."));
            }
            self.working(|| {
                let mut report = AddReport::default();
                for (at, &file) in files.iter().enumerate() {
                    let original = match engine.original(file) {
                        Ok(original) => original,
                        Err(error) => {
                            report.failed.push(NotAdded {
                                name: String::new(),
                                reason: error.message,
                            });
                            continue;
                        }
                    };
                    let mut work = VaultWork {
                        name: original.name.clone(),
                        number: at + 1,
                        count: files.len(),
                        done: 0,
                        total: 2 * u64::try_from(original.size()).unwrap_or(0),
                    };
                    self.progress(Some(work.clone()));
                    let added = original.open().and_then(|mut file| {
                        vault
                            .add(
                                &mut file,
                                &original.name,
                                &original.shown,
                                original.modified_ms,
                                &self.cancel,
                                |done| {
                                    // A piece is 64 KiB. Showing each would only cost time.
                                    if done >= work.done + (1 << 20) {
                                        work.done = done;
                                        self.progress(Some(work.clone()));
                                    }
                                },
                            )
                            .map_err(|problem| {
                                report.cancelled |= problem == Problem::Cancelled;
                                why(problem)
                            })
                    });
                    match added {
                        Ok(item) => report.added.push(Added {
                            file_id: file,
                            item_id: item.id.clone(),
                            name: original.name,
                            path: original.shown,
                            synced: original.synced,
                        }),
                        Err(_) if report.cancelled => break,
                        Err(error) => report.failed.push(NotAdded {
                            name: original.name,
                            reason: error.message,
                        }),
                    }
                }
                Ok(report)
            })
        })
    }

    /// Deletes an original after its copy in the vault was read once more, whole. The person approved this file.
    pub fn remove_original(&self, engine: &Engine, id: &str, file: i64) -> Result<()> {
        self.cancel.store(false, Ordering::Relaxed);
        self.with(|vault| {
            let hash = vault
                .items()
                .iter()
                .find(|item| item.id == id)
                .ok_or_else(|| why(Problem::NotFound))?
                .hash;
            vault
                .read(id, &self.cancel, &mut |_| Ok(true))
                .map_err(why)?;
            engine.remove_original(file, &hash)
        })
    }

    /// Plain text only, and only in memory.
    pub fn text(&self, id: &str) -> Result<VaultText> {
        self.with(|vault| {
            let text = vault.read_text(id, MOST_TEXT).map_err(why)?;
            let size = vault
                .items()
                .iter()
                .find(|item| item.id == id)
                .map_or(0, |item| item.size);
            Ok(VaultText {
                text: text.map(|text| text.to_string()),
                cut: size > MOST_TEXT as u64,
            })
        })
    }

    /// Writes a copy that is not encrypted. Returns its path, to show.
    pub fn save_copy(&self, id: &str, folder: &Path) -> Result<String> {
        self.cancel.store(false, Ordering::Relaxed);
        self.with(|vault| {
            if folder.starts_with(vault.folder()) {
                return Err(invalid("Choose a folder outside the vault."));
            }
            let item = vault.items().iter().find(|item| item.id == id);
            let mut work = VaultWork {
                name: item.map_or_else(String::new, |item| item.name.clone()),
                number: 1,
                count: 1,
                done: 0,
                total: item.map_or(0, |item| item.size),
            };
            self.progress(Some(work.clone()));
            self.working(|| {
                vault.take_out(id, folder, &self.cancel, |done| {
                    if done >= work.done + (1 << 20) {
                        work.done = done;
                        self.progress(Some(work.clone()));
                    }
                })
            })
            .map(|path| path.display().to_string())
            .map_err(why)
        })
    }

    /// Deletes a file from the vault for good. The person approved it.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.with(|vault| vault.remove(id).map_err(why))
    }
}

pub fn read<T: for<'a> Deserialize<'a>>(file: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// The old one or the new one, never half of one.
pub fn write(file: &Path, value: &impl Serialize) -> Result<()> {
    let part = file.with_added_extension("part");
    let bytes = serde_json::to_vec(value).map_err(|_| why(Problem::Damaged))?;
    fs::write(&part, bytes)
        .and_then(|()| fs::File::open(&part)?.sync_all().or(Ok(())))
        .and_then(|()| fs::rename(&part, file))
        .map_err(|error| why(error.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofile_core::{JobState, SearchQuery, SystemFolders};
    use tempfile::TempDir;

    const PASSWORD: &str = "correct horse battery";

    struct Setup {
        engine: Engine,
        vaults: Arc<Vaults>,
        temp: TempDir,
    }

    fn quick() -> Cost {
        Cost {
            memory_kib: 64,
            passes: 1,
            lanes: 1,
        }
    }

    impl Setup {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            for folder in ["files", "data", "out"] {
                fs::create_dir(temp.path().join(folder)).unwrap();
            }
            let engine = Engine::open(&temp.path().join("data"), SystemFolders::default()).unwrap();
            let vaults = Vaults::with_cost(&temp.path().join("data"), quick());
            Self {
                engine,
                vaults,
                temp,
            }
        }

        fn files(&self) -> PathBuf {
            self.temp.path().join("files")
        }

        fn scan(&self) {
            let roots = self.engine.with(|index| index.list_roots()).unwrap();
            let root = match roots.into_iter().next() {
                Some(root) => root,
                None => self
                    .engine
                    .with(|index| index.add_root(&self.files()))
                    .unwrap(),
            };
            let job = self.engine.with(|index| index.start_scan(root.id)).unwrap();
            loop {
                let state = self
                    .engine
                    .with(|index| index.scan_job(job.id))
                    .unwrap()
                    .state;
                if !matches!(state, JobState::Queued | JobState::Running) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn ids(&self, text: &str) -> Vec<i64> {
            let query = SearchQuery {
                text: text.into(),
                ..Default::default()
            };
            let page = self
                .engine
                .with(|index| index.search_files(&query))
                .unwrap();
            page.items.iter().map(|file| file.id).collect()
        }

        fn made(&self) -> String {
            let key = self
                .vaults
                .create(&self.engine, &self.files(), PASSWORD)
                .unwrap();
            self.vaults.confirm(&key).unwrap();
            key
        }
    }

    #[test]
    fn a_file_goes_in_its_original_goes_and_it_comes_out_again() {
        let setup = Setup::new();
        let (engine, vaults) = (&setup.engine, &setup.vaults);
        fs::write(setup.files().join("lease.txt"), "rent 18,500").unwrap();
        setup.scan();
        assert_eq!(vaults.view().state, VaultState::None);
        let key = vaults.create(engine, &setup.files(), PASSWORD).unwrap();
        let file = setup.ids("lease")[0];
        assert!(
            vaults.add(engine, &[file]).is_err(),
            "the key is not written down yet"
        );
        assert!(vaults.confirm("wrong").is_err());
        vaults.confirm(&key).unwrap();

        let report = vaults.add(engine, &[file, 9999]).unwrap();
        assert_eq!((report.added.len(), report.failed.len()), (1, 1));
        assert!(setup.files().join("lease.txt").exists());
        let id = report.added[0].item_id.clone();
        vaults.remove_original(engine, &id, file).unwrap();
        assert!(!setup.files().join("lease.txt").exists());
        assert!(setup.ids("lease").is_empty());

        // The vault lies in an approved folder, and is left out of it.
        setup.scan();
        assert!(setup.ids("sealed").is_empty() && setup.ids("vault").is_empty());

        assert_eq!(
            vaults.text(&id).unwrap().text.as_deref(),
            Some("rent 18,500")
        );
        let out = setup.temp.path().join("out");
        let saved = vaults.save_copy(&id, &out).unwrap();
        assert_eq!(fs::read(saved).unwrap(), b"rent 18,500");
        let inside = PathBuf::from(vaults.view().folder.unwrap());
        assert!(vaults.save_copy(&id, &inside).is_err());

        vaults.lock();
        assert_eq!(vaults.view().state, VaultState::Locked);
        assert!(vaults.view().items.is_empty());
        for locked in [
            vaults.text(&id).map(drop),
            vaults.save_copy(&id, &out).map(drop),
            vaults.remove(&id),
        ] {
            assert!(locked.unwrap_err().message.contains("locked"));
        }
        assert!(vaults.unlock(engine, SecretKind::Password, "no").is_err());
        vaults.unlock(engine, SecretKind::Recovery, &key).unwrap();
        vaults.remove(&id).unwrap();
        assert!(vaults.view().items.is_empty());
    }

    #[test]
    fn an_original_stays_when_the_copy_is_damaged() {
        let setup = Setup::new();
        fs::write(setup.files().join("lease.txt"), "rent").unwrap();
        setup.scan();
        setup.made();
        let file = setup.ids("lease")[0];
        let report = setup.vaults.add(&setup.engine, &[file]).unwrap();
        let id = &report.added[0].item_id;
        let sealed = Path::new(&setup.vaults.view().folder.unwrap()).join(format!("{id}.sealed"));
        let mut bytes = fs::read(&sealed).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&sealed, bytes).unwrap();
        assert!(
            setup
                .vaults
                .remove_original(&setup.engine, id, file)
                .is_err()
        );
        assert!(setup.files().join("lease.txt").exists());
    }

    #[test]
    fn the_place_is_remembered_and_the_app_lock_too() {
        let setup = Setup::new();
        let (engine, vaults) = (&setup.engine, &setup.vaults);
        assert!(
            vaults.set_hello(true).is_err(),
            "nothing but a password comes first"
        );
        vaults.lock_app();
        assert!(!vaults.is_locked());
        let key = setup.made();
        // As earlier versions wrote it: the header of the vault and nothing else.
        let header = vaults.with(|vault| Ok(vault.header())).unwrap();
        let data = setup.temp.path().join("data");
        fs::write(
            data.join(LOCK_FILE),
            serde_json::json!({ "header": header }).to_string(),
        )
        .unwrap();
        *hold(&vaults.lock) = read(&data.join(LOCK_FILE));
        assert!(vaults.view().shares_password);
        assert!(vaults.forget().is_err());
        vaults
            .set_password(SecretKind::Password, PASSWORD, "another long password")
            .unwrap();
        vaults.lock();

        let again = Vaults::with_cost(&data, quick());
        assert!(again.is_locked());
        assert_eq!(again.view().state, VaultState::Locked);
        assert!(again.unlock_app(SecretKind::Password, PASSWORD).is_err());
        assert!(again.is_locked());
        again
            .unlock_app(SecretKind::Password, "another long password")
            .unwrap();
        assert!(!again.is_locked());
        again.lock_app();
        again.unlock_app(SecretKind::Recovery, &key).unwrap();
        again.unlock(engine, SecretKind::Recovery, &key).unwrap();
        assert!(
            again
                .remove_app_password(SecretKind::Password, "no")
                .is_err()
        );
        again
            .remove_app_password(SecretKind::Recovery, &key)
            .unwrap();
        assert!(!Vaults::with_cost(&data, quick()).is_locked());
        again.forget().unwrap();
        assert_eq!(
            Vaults::with_cost(&data, quick()).view().state,
            VaultState::None
        );

        // A lock that is damaged does not open by itself.
        fs::write(data.join(LOCK_FILE), "half").unwrap();
        let damaged = Vaults::with_cost(&data, quick());
        assert!(damaged.is_locked() && damaged.unlock_app(SecretKind::Password, "").is_err());
    }

    #[test]
    fn neofile_has_a_password_without_any_vault() {
        let setup = Setup::new();
        let vaults = &setup.vaults;
        assert!(vaults.set_app_password(None, "1234567").is_err());
        assert!(!vaults.lock_view().on);
        let key = vaults.set_app_password(None, "eight 88").unwrap();
        assert!(vaults.lock_view().on && !vaults.is_locked());
        // Not without the old one, and with a wrong one nothing changes.
        assert!(vaults.set_app_password(None, "a new password").is_err());
        let wrong = Some((SecretKind::Password, "wrong"));
        assert!(vaults.set_app_password(wrong, "a new password").is_err());

        let data = setup.temp.path().join("data");
        let again = Vaults::with_cost(&data, quick());
        assert!(again.is_locked());
        assert!(again.unlock_app(SecretKind::Password, "eight 8").is_err());
        again.unlock_app(SecretKind::Recovery, &key).unwrap();
        let old = Some((SecretKind::Recovery, key.as_str()));
        again.set_app_password(old, "a new password").unwrap();
        again.lock_app();
        for (kind, secret) in [
            (SecretKind::Password, "eight 88"),
            (SecretKind::Recovery, key.as_str()),
        ] {
            assert!(again.unlock_app(kind, secret).is_err() && again.is_locked());
        }
        again
            .unlock_app(SecretKind::Password, "a new password")
            .unwrap();

        // A vault has nothing to do with it.
        again
            .create(&setup.engine, &setup.files(), PASSWORD)
            .unwrap();
        again
            .set_password(SecretKind::Password, PASSWORD, "another long password")
            .unwrap();
        again.forget().unwrap();
        again.lock_app();
        again
            .unlock_app(SecretKind::Password, "a new password")
            .unwrap();
    }

    #[test]
    fn windows_hello_opens_it_only_when_allowed_and_sure() {
        let setup = Setup::new();
        let vaults = &setup.vaults;
        vaults.set_app_password(None, "eight 88").unwrap();
        vaults.lock_app();
        assert!(vaults.unlock_with(|| panic!("not allowed yet")).is_err());
        vaults.set_hello(true).unwrap();
        assert!(vaults.unlock_with(|| Err(app_locked())).is_err());
        assert!(vaults.is_locked());
        vaults.unlock_with(|| Ok(())).unwrap();
        assert!(!vaults.is_locked());
        // It stays allowed after a restart and with a new password.
        let old = Some((SecretKind::Password, "eight 88"));
        vaults.set_app_password(old, "a new password").unwrap();
        let again = Vaults::with_cost(&setup.temp.path().join("data"), quick());
        assert!(again.lock_view().hello);
        again.set_hello(false).unwrap();
        assert!(again.unlock_with(|| Ok(())).is_err() && again.is_locked());
    }

    #[test]
    fn it_locks_by_itself_when_nobody_uses_it() {
        let setup = Setup::new();
        let vaults = &setup.vaults;
        setup.made();
        vaults.set_app_password(None, "eight 88").unwrap();
        let later = |minutes: u64| SystemTime::now() + Duration::from_secs(minutes * 60);
        // With the PC, once each time it is locked.
        vaults.pc_locked(false);
        vaults.lock_if_idle(later(9));
        assert_eq!(vaults.view().state, VaultState::Open);
        vaults.set_idle(0).unwrap();
        vaults.lock_if_idle(later(9999));
        assert_eq!(vaults.view().state, VaultState::Open);
        assert!(vaults.set_idle(7).is_err());
        vaults.set_idle(5).unwrap();
        vaults.lock_if_idle(later(6));
        assert_eq!(vaults.view().state, VaultState::Locked);
        assert!(vaults.is_locked());
    }

    #[test]
    fn a_vault_on_a_drive_that_is_away_is_not_lost() {
        let setup = Setup::new();
        let vaults = &setup.vaults;
        setup.made();
        vaults.lock();
        let folder = PathBuf::from(vaults.view().folder.unwrap());
        let away = setup.temp.path().join("away");
        fs::rename(&folder, &away).unwrap();
        assert_eq!(vaults.view().state, VaultState::Missing);
        assert!(
            vaults
                .unlock(&setup.engine, SecretKind::Password, PASSWORD)
                .is_err()
        );
        assert!(vaults.choose(&setup.files()).is_err());
        vaults.choose(&away).unwrap();
        vaults
            .unlock(&setup.engine, SecretKind::Password, PASSWORD)
            .unwrap();
    }
}
