//! Calls to Windows need unsafe code. It is kept to this file.
#![allow(unsafe_code)]

use super::Started;
use crate::message::{Failure, Setup, Stamp};
use std::ffi::{OsStr, OsString, c_void};
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::mem::{size_of, zeroed};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, LocalFree, SetHandleInformation, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT,
    SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    ACL, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, FreeSid, GetTokenInformation,
    OBJECT_INHERIT_ACE, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, TOKEN_QUERY,
    TokenIsAppContainer,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_SHARE_READ,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::ErrorReporting::WerAddExcludedApplication;
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOBOBJECTINFOCLASS,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, InitializeProcThreadAttributeList,
    OpenProcessToken, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
    STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
};

/// The name of the AppContainer. Windows keeps a profile under it for each user.
const CONTAINER: &str = "Nearfold.ModelRunner";
/// All that a new process gets to know, in the order that Windows wants. It cannot start a program in
/// an AppContainer without the first, which it changes to a folder of the AppContainer.
const ENVIRONMENT: [&str; 2] = ["LOCALAPPDATA", "SystemRoot"];
/// To end after it was told to.
const GOODBYE_MS: u32 = 1000;

pub fn is_cloud_only(metadata: &Metadata) -> bool {
    let cloud = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_OFFLINE;
    metadata.file_attributes() & cloud != 0
}

/// While it is open, others can read it but not change, move or delete it.
pub fn open_model(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

pub fn stamp(file: &File) -> io::Result<Stamp> {
    Ok(Stamp {
        size: file.metadata()?.len(),
        identity: [0; 6],
    })
}

/// The host and llama-server, which are in one job. Windows ends both when the job is closed, also if
/// that is because the app was killed.
pub struct Process {
    host: OwnedHandle,
    id: u32,
    job: OwnedHandle,
}

/// Starts the host inside an AppContainer that was given no rights, and inside a job with the limits.
/// llama-server, which the host starts, is in both too.
pub fn start(
    host: &Path,
    server: &Path,
    model: &Path,
    memory_bytes: u64,
) -> Result<Started, Failure> {
    if !host.is_file() {
        return Err(Failure::NotAvailable);
    }
    let not_confined = |_| Failure::NotConfined;
    for program in [host, server] {
        no_crash_reports_for(program).map_err(not_confined)?;
    }
    let container = Container::new().map_err(not_confined)?;
    // An AppContainer may read almost nothing, so it needs a right to these. If the right cannot be
    // given, as in "Program Files", it may be there already. If not, the start fails.
    let programs = server.parent().ok_or(Failure::NotAvailable)?;
    for path in [host, programs, model] {
        let _ = container.allow_reading(path);
    }
    let job = make_job(memory_bytes).map_err(not_confined)?;
    launch(host, programs, &container, job).map_err(|_| Failure::NotAvailable)
}

/// Windows keeps this for the user, under the program's file name. The error mode that the host sets
/// covers most crashes; this covers the rest.
fn no_crash_reports_for(program: &Path) -> io::Result<()> {
    let name = wide(program.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    // SAFETY: `name` ends with a zero and outlives the call. 0 means this user only.
    check(unsafe { WerAddExcludedApplication(name.as_ptr(), 0) })
}

fn check(result: i32) -> io::Result<()> {
    match result {
        0.. => Ok(()),
        _ => Err(io::Error::from_raw_os_error(result)),
    }
}

/// For calls that return 0 when they fail.
fn succeeded(result: i32) -> io::Result<()> {
    match result {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The identity of the AppContainer.
struct Container(PSID);

impl Container {
    fn new() -> io::Result<Self> {
        let name = wide(CONTAINER);
        let mut sid: PSID = null_mut();
        // SAFETY: the texts end with a zero, and there are no capabilities. The result is freed on
        // drop. This fails if the profile exists already, which the second call then finds.
        unsafe {
            let made = CreateAppContainerProfile(
                name.as_ptr(),
                name.as_ptr(),
                name.as_ptr(),
                null(),
                0,
                &raw mut sid,
            );
            if made < 0 {
                check(DeriveAppContainerSidFromAppContainerName(
                    name.as_ptr(),
                    &raw mut sid,
                ))?;
            }
        }
        Ok(Self(sid))
    }

    /// Adds to the rights that a file or folder has already. For a folder it covers what is in it.
    fn allow_reading(&self, path: &Path) -> io::Result<()> {
        let error = |code| match code {
            0 => Ok(()),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        };
        let name = wide(path);
        let mut old: *mut ACL = null_mut();
        let mut new: *mut ACL = null_mut();
        let mut descriptor = null_mut();
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: FILE_GENERIC_READ | FILE_GENERIC_EXECUTE,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: if path.is_dir() {
                OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
            } else {
                0
            },
            Trustee: TRUSTEE_W {
                pMultipleTrustee: null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: self.0.cast(),
            },
        };
        // SAFETY: `name` ends with a zero. `old` points into `descriptor`, and that and `new` are
        // freed after their last use.
        unsafe {
            let result = error(GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &raw mut old,
                null_mut(),
                &raw mut descriptor,
            ))
            .and_then(|()| error(SetEntriesInAclW(1, &raw const entry, old, &raw mut new)))
            .and_then(|()| {
                error(SetNamedSecurityInfoW(
                    name.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    new,
                    null(),
                ))
            });
            LocalFree(new.cast());
            LocalFree(descriptor);
            result
        }
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY: made by one of the two calls in `new`, whose results are freed this way.
        unsafe {
            FreeSid(self.0);
        }
    }
}

fn make_job(memory_bytes: u64) -> io::Result<OwnedHandle> {
    // SAFETY: no attributes and no name; the handle is checked before use and then owned.
    let job = unsafe {
        let handle = CreateJobObjectW(null(), null());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(handle)
    };
    // SAFETY: a plain structure of numbers, for which zero means unset.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    // The host and llama-server, which so cannot start another program.
    limits.BasicLimitInformation.ActiveProcessLimit = 2;
    limits.ProcessMemoryLimit = usize::try_from(memory_bytes).unwrap_or(usize::MAX);
    set(&job, JobObjectExtendedLimitInformation, &limits)?;
    // The clipboard, other programs' windows, and settings of the system.
    let restrictions = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_DESKTOP
            | JOB_OBJECT_UILIMIT_EXITWINDOWS,
    };
    set(&job, JobObjectBasicUIRestrictions, &restrictions)?;
    Ok(job)
}

fn set<T>(job: &OwnedHandle, class: JOBOBJECTINFOCLASS, value: &T) -> io::Result<()> {
    // SAFETY: the handle is open, and the size is that of the structure passed.
    succeeded(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            class,
            (&raw const *value).cast(),
            size_of::<T>() as u32,
        )
    })
}

/// Rust's own `Command` cannot start a program in an AppContainer.
fn launch(
    host: &Path,
    folder: &Path,
    container: &Container,
    job: OwnedHandle,
) -> io::Result<Started> {
    let (their_input, input) = pipe()?;
    let (output, their_output) = pipe()?;
    // An AppContainer cannot open this itself, and llama-server needs it.
    let nothing = OpenOptions::new().read(true).write(true).open("NUL")?;
    let theirs = [
        their_input.as_raw_handle(),
        their_output.as_raw_handle(),
        nothing.as_raw_handle(),
    ];
    for handle in theirs {
        // SAFETY: the handle is open.
        succeeded(unsafe {
            SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT)
        })?;
    }
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: container.0,
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let jobs = [job.as_raw_handle()];
    let mut attributes = Attributes::new(3)?;
    // SAFETY: the three values outlive `attributes`, which is dropped first.
    unsafe {
        attributes.add(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
        // Nothing else is inherited, whatever the app has open.
        attributes.add(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &theirs)?;
        attributes.add(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
    }
    // SAFETY: a plain structure of numbers and pointers, for which zero means unset.
    let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = theirs[0];
    startup.StartupInfo.hStdOutput = theirs[1];
    startup.StartupInfo.hStdError = theirs[2];
    startup.lpAttributeList = attributes.pointer();
    // A path cannot hold a quotation mark.
    let mut quoted = OsString::from("\"");
    quoted.push(host);
    quoted.push("\"");
    let mut command = wide(quoted);
    // Each ends with a zero, and the whole with another.
    let mut environment: Vec<u16> = Vec::new();
    for name in ENVIRONMENT {
        if let Some(value) = std::env::var_os(name) {
            let mut line = OsString::from(name);
            line.push("=");
            line.push(value);
            environment.extend(wide(line));
        }
    }
    environment.push(0);
    let program = wide(host);
    let folder = wide(folder);
    // SAFETY: as above.
    let mut about: PROCESS_INFORMATION = unsafe { zeroed() };
    // SAFETY: all texts end with a zero, `command` may be written to, and everything passed outlives
    // the call.
    succeeded(unsafe {
        CreateProcessW(
            program.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            environment.as_ptr().cast(),
            folder.as_ptr(),
            (&raw const startup).cast(),
            &raw mut about,
        )
    })?;
    drop(attributes);
    // SAFETY: the call succeeded, so both are open handles that belong to us.
    let (host, _thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(about.hProcess),
            OwnedHandle::from_raw_handle(about.hThread),
        )
    };
    Ok(Started {
        process: Process {
            host,
            id: about.dwProcessId,
            job,
        },
        input: File::from(input),
        output: File::from(output),
        folder: None,
    })
}

/// The end to read from and the end to write to.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write): (HANDLE, HANDLE) = (null_mut(), null_mut());
    let private: *const SECURITY_ATTRIBUTES = null();
    // SAFETY: both results outlive the call, and are owned only after it succeeded.
    unsafe {
        succeeded(CreatePipe(&raw mut read, &raw mut write, private, 0))?;
        Ok((
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        ))
    }
}

/// What a new process gets besides the usual.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: the first call only tells the size. The second gets a buffer of that size, which is
        // aligned for pointers.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), count, 0, &raw mut bytes);
            let mut buffer = vec![0_usize; bytes.div_ceil(size_of::<usize>())];
            succeeded(InitializeProcThreadAttributeList(
                buffer.as_mut_ptr().cast(),
                count,
                0,
                &raw mut bytes,
            ))?;
            Ok(Self(buffer))
        }
    }

    fn pointer(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }

    /// # Safety
    /// `value` must be what this attribute expects, and must outlive this list.
    unsafe fn add<T>(&mut self, attribute: u32, value: &T) -> io::Result<()> {
        // SAFETY: promised by the caller. The list has room, as `new` was told how many there are.
        succeeded(unsafe {
            UpdateProcThreadAttribute(
                self.pointer(),
                0,
                attribute as usize,
                (&raw const *value).cast(),
                size_of::<T>(),
                null_mut(),
                null(),
            )
        })
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: `new` succeeded, so this is a complete list.
        unsafe { DeleteProcThreadAttributeList(self.pointer()) }
    }
}

impl Process {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn has_ended(&mut self) -> bool {
        self.wait(0)
    }

    fn wait(&self, milliseconds: u32) -> bool {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(self.host.as_raw_handle(), milliseconds) != WAIT_TIMEOUT }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle is open.
        unsafe {
            TerminateJobObject(self.job.as_raw_handle(), 1);
        }
        self.wait(GOODBYE_MS);
    }
}

pub type Socket = TcpStream;

/// Enough for a program on the same PC that listens. One that is still starting is asked again.
const TRY: Duration = Duration::from_millis(250);

/// A port of this PC. Windows lets only programs of the same AppContainer reach it, and lets those
/// reach nothing else, so nobody can take the port and be sent the key.
pub struct Address(u16);

impl Address {
    pub fn socket_file(_setup: &Setup) -> Option<PathBuf> {
        None
    }

    pub fn arguments(&self) -> [String; 4] {
        [
            "--host".into(),
            Ipv4Addr::LOCALHOST.to_string(),
            "--port".into(),
            self.0.to_string(),
        ]
    }

    pub fn connect(&self) -> io::Result<Socket> {
        TcpStream::connect((Ipv4Addr::LOCALHOST, self.0))
    }

    /// For as long as llama-server may not listen yet. In an AppContainer, Windows does not say that nobody
    /// listens: it keeps trying for about 21 seconds.
    pub fn try_connect(&self) -> io::Result<Socket> {
        TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.0).into(), TRY)
    }
}

/// llama-server gets the same error mode.
pub fn prepare_host() -> io::Result<()> {
    // SAFETY: takes flags only.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    Ok(())
}

/// The host, after it checked that it is in the AppContainer.
pub struct Confined {
    model: String,
    /// Stays open, so that the file cannot be changed.
    _file: File,
}

pub fn confine(setup: &Setup) -> Result<Confined, Failure> {
    if !in_container().unwrap_or(false) {
        return Err(Failure::NotConfined);
    }
    let file = open_model(Path::new(&setup.model)).map_err(|_| Failure::ModelUnreadable)?;
    if stamp(&file).ok() != Some(setup.stamp) {
        return Err(Failure::ModelChanged);
    }
    Ok(Confined {
        model: setup.model.clone(),
        _file: file,
    })
}

/// For a host that does the work itself. The app put it into the AppContainer and gave that the right to read
/// both folders.
pub fn confine_reading(_programs: &Path, _model: &Path, _memory: u64) -> Result<(), Failure> {
    if in_container().unwrap_or(false) {
        Ok(())
    } else {
        Err(Failure::NotConfined)
    }
}

/// Reads as empty and swallows what is written. The app opened it as the host's error output.
pub fn nothing() -> io::Result<Stdio> {
    Ok(io::stderr().as_handle().try_clone_to_owned()?.into())
}

fn in_container() -> io::Result<bool> {
    let mut token: HANDLE = null_mut();
    let mut answer = 0_u32;
    let mut size = 0;
    // SAFETY: the results outlive the calls, the handle is owned once it is open, and the size is that
    // of `answer`.
    unsafe {
        succeeded(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &raw mut token,
        ))?;
        let token = OwnedHandle::from_raw_handle(token);
        succeeded(GetTokenInformation(
            token.as_raw_handle(),
            TokenIsAppContainer,
            (&raw mut answer).cast(),
            size_of::<u32>() as u32,
            &raw mut size,
        ))?;
    }
    Ok(answer != 0)
}

impl Confined {
    pub fn address(&self) -> Result<Address, Failure> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .map(|address| Address(address.port()))
            .map_err(|_| Failure::NotAvailable)
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn command(&self, setup: &Setup) -> Command {
        let mut command = Command::new(&setup.server);
        command.env_clear().creation_flags(CREATE_NO_WINDOW);
        for name in ENVIRONMENT {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
    }
}
