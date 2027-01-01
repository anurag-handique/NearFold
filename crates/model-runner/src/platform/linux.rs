use super::Started;
use crate::message::{Failure, Setup, Stamp};
use landlock::{
    ABI, Access, AccessFs, BitFlags, CompatLevel, Compatible, PathBeneath, PathFd, Ruleset,
    RulesetAttr, RulesetCreated, RulesetCreatedAttr, RulesetStatus, Scope,
};
use rustix::process::{
    DumpableBehavior, Pid, Resource, Rlimit, Signal, getppid, set_dumpable_behavior,
    set_parent_process_death_signal, setrlimit,
};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen as Length, SeccompCmpOp as Compare,
    SeccompCondition as Condition, SeccompFilter, SeccompRule, apply_filter, sock_filter,
};
use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, Metadata};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio, exit};
use std::thread;
use std::time::{Duration, Instant};

/// For the host alone, which only passes text on.
const HOST_MEMORY: u64 = 512 << 20;
/// To end after its input was closed.
const GOODBYE: Duration = Duration::from_secs(1);

pub fn is_cloud_only(_metadata: &Metadata) -> bool {
    false
}

pub fn open_model(path: &Path) -> io::Result<File> {
    File::open(path)
}

/// Linux cannot keep others from changing a file, but any change moves its last time (`ctime`),
/// which programs cannot set.
pub fn stamp(file: &File) -> io::Result<Stamp> {
    let metadata = file.metadata()?;
    Ok(Stamp {
        size: metadata.size(),
        identity: [
            metadata.dev() as i64,
            metadata.ino() as i64,
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        ],
    })
}

/// The host, which ends llama-server by ending, and the folder of the socket.
pub struct Process {
    child: Child,
    folder: PathBuf,
}

pub fn start(
    host: &Path,
    _server: &Path,
    _model: &Path,
    _memory_bytes: u64,
) -> Result<Started, Failure> {
    let folder = make_folder().map_err(|_| Failure::NotAvailable)?;
    let text = folder.to_str().map(str::to_owned);
    let child = Command::new(host)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(child) = child else {
        let _ = fs::remove_dir(&folder);
        return Err(Failure::NotAvailable);
    };
    // Ends the process if it is dropped from here on.
    let mut process = Process { child, folder };
    match (process.child.stdin.take(), process.child.stdout.take()) {
        (Some(input), Some(output)) if text.is_some() => Ok(Started {
            process,
            input: File::from(OwnedFd::from(input)),
            output: File::from(OwnedFd::from(output)),
            folder: text,
        }),
        _ => Err(Failure::NotAvailable),
    }
}

/// Only this user can open it. The name of a socket may have 107 bytes, so the folder is a short one.
fn make_folder() -> io::Result<PathBuf> {
    let base = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_dir() && path.as_os_str().len() < 50)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let folder = base.join(format!("nearfold-{name}"));
    DirBuilder::new().mode(0o700).create(&folder)?;
    Ok(folder)
}

impl Process {
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn has_ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let end = Instant::now() + GOODBYE;
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
            thread::sleep(Duration::from_millis(2));
        }
        let _ = fs::remove_file(self.folder.join(SOCKET));
        let _ = fs::remove_dir(&self.folder);
    }
}

const SOCKET: &str = "llama.sock";

pub type Socket = UnixStream;

/// A socket file rather than a network port, so that nothing here needs the network at all.
pub struct Address(PathBuf);

impl Address {
    pub fn socket_file(setup: &Setup) -> Option<PathBuf> {
        Some(Path::new(setup.folder.as_ref()?).join(SOCKET))
    }

    pub fn arguments(&self) -> [String; 2] {
        ["--host".into(), self.0.to_string_lossy().into_owned()]
    }

    pub fn connect(&self) -> io::Result<Socket> {
        UnixStream::connect(&self.0)
    }

    /// For as long as llama-server may not listen yet. Linux says so at once.
    pub fn try_connect(&self) -> io::Result<Socket> {
        self.connect()
    }
}

pub fn prepare_host() -> io::Result<()> {
    close_inherited_files()?;
    no_crash_reports()?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    Ok(())
}

/// Rust opens files so that other programs do not inherit them, but a library in the app may not.
fn close_inherited_files() -> io::Result<()> {
    let open: Vec<RawFd> = fs::read_dir("/proc/self/fd")?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .filter(|&number| number > 2)
        .collect();
    for number in open {
        // The one that listed the folder is closed already.
        if fs::read_link(format!("/proc/self/fd/{number}")).is_err() {
            continue;
        }
        #[allow(unsafe_code)]
        // SAFETY: called before this process opens anything, so nothing here owns the number.
        unsafe {
            rustix::io::close(number);
        }
    }
    Ok(())
}

/// A core dump holds the program's memory, and some systems offer to send it to their makers.
/// llama-server inherits the limit. It is 1 and not 0, because Linux still hands a dump to a crash
/// reporting program at 0 but never at 1.
fn no_crash_reports() -> io::Result<()> {
    limit(Resource::Core, 1, 1)
}

fn limit(resource: Resource, current: u64, maximum: u64) -> io::Result<()> {
    let limit = Rlimit {
        current: Some(current),
        maximum: Some(maximum),
    };
    Ok(setrlimit(resource, limit)?)
}

/// The host after it was locked down.
pub struct Confined {
    host: PathBuf,
    /// Stays open for llama-server, which gets this very file and not a name.
    model: File,
    model_path: String,
    socket: PathBuf,
}

pub fn confine(setup: &Setup) -> Result<Confined, Failure> {
    let host = env::current_exe().map_err(|_| Failure::NotAvailable)?;
    let model = open_model(Path::new(&setup.model)).map_err(|_| Failure::ModelUnreadable)?;
    // Another file could have taken its place since the app checked it.
    if stamp(&model).ok() != Some(setup.stamp) {
        return Err(Failure::ModelChanged);
    }
    let folder = Path::new(setup.folder.as_ref().ok_or(Failure::NotAvailable)?);
    let server = Path::new(&setup.server);
    let programs = server.parent().ok_or(Failure::NotAvailable)?;
    let lock = || -> Result<(), Box<dyn std::error::Error>> {
        limit(
            Resource::Data,
            HOST_MEMORY.min(setup.memory_bytes),
            setup.memory_bytes,
        )?;
        allow_files(&host, programs, &model, Some(folder))?;
        block_calls(true)?;
        Ok(())
    };
    lock().map_err(|_| Failure::NotConfined)?;
    if !server.is_file() || !is_locked() {
        return Err(Failure::NotConfined);
    }
    Ok(Confined {
        host,
        model_path: format!("/proc/self/fd/{}", model.as_raw_fd()),
        model,
        socket: folder.join(SOCKET),
    })
}

/// Locks this process down for good, for a host that does the work itself. It can read the two folders
/// and system files, start nothing it could not start before, and connect to nothing.
pub fn confine_reading(programs: &Path, model: &Path, memory_bytes: u64) -> Result<(), Failure> {
    let host = env::current_exe().map_err(|_| Failure::NotAvailable)?;
    let model = File::open(model).map_err(|_| Failure::ModelUnreadable)?;
    let lock = || -> Result<(), Box<dyn std::error::Error>> {
        limit(Resource::Data, memory_bytes, memory_bytes)?;
        allow_files(&host, programs, &model, None)?;
        block_calls(false)
    };
    lock().map_err(|_| Failure::NotConfined)?;
    if is_locked() {
        Ok(())
    } else {
        Err(Failure::NotConfined)
    }
}

/// Reads as empty and swallows what is written.
pub fn nothing() -> io::Result<Stdio> {
    Ok(Stdio::null())
}

/// Tries what must not work any more, rather than trusting that no error means success.
fn is_locked() -> bool {
    let denied = |result: io::Result<()>| {
        result.is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied)
    };
    denied(fs::read_dir("/").map(|_| ()))
        && denied(File::open("/etc/passwd").map(|_| ()))
        && denied(std::net::UdpSocket::bind("127.0.0.1:0").map(|_| ()))
        && denied(std::net::TcpListener::bind("127.0.0.1:0").map(|_| ()))
}

/// Landlock: a process may give up rights to files, and everything it starts gives them up too.
fn allow_files(
    host: &Path,
    programs: &Path,
    model: &File,
    folder: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let run = AccessFs::from_read(ABI::V1);
    let read = BitFlags::from(AccessFs::ReadFile);
    let rules = Ruleset::default()
        // Without these there is no protection worth the name (Linux 5.13).
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(ABI::V1))?
        // Newer systems can also stop these. Older ones have the list in `block_calls`.
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::from_all(ABI::V5))?
        .scope(Scope::AbstractUnixSocket | Scope::Signal)?
        .create()?;
    let rules = add(rules, programs, run)?;
    let rules = add(rules, host, run & AccessFs::from_file(ABI::V1))?;
    let mut rules = rules.add_rule(PathBeneath::new(model, read))?;
    // The system's own libraries. None of these holds anything of the user.
    for system in ["/usr/lib", "/usr/lib64", "/usr/lib32", "/lib", "/lib64"] {
        rules = add_if_present(rules, system, run)?;
    }
    for system in [
        "/etc/ld.so.cache",
        "/dev/urandom",
        "/proc/cpuinfo",
        "/proc/meminfo",
    ] {
        rules = add_if_present(rules, system, read)?;
    }
    // Which processor cores there are.
    rules = add_if_present(rules, "/sys/devices/system", read | AccessFs::ReadDir)?;
    rules = add_if_present(rules, "/dev/null", read | AccessFs::WriteFile)?;
    if let Some(folder) = folder {
        rules = add(rules, folder, AccessFs::MakeSock | AccessFs::RemoveFile)?;
    }
    let status = rules.restrict_self()?;
    if status.ruleset == RulesetStatus::NotEnforced || !status.no_new_privs {
        return Err("not enforced".into());
    }
    Ok(())
}

fn add(
    rules: RulesetCreated,
    path: &Path,
    access: BitFlags<AccessFs>,
) -> Result<RulesetCreated, Box<dyn std::error::Error>> {
    Ok(rules.add_rule(PathBeneath::new(PathFd::new(path)?, access))?)
}

fn add_if_present(
    rules: RulesetCreated,
    path: &str,
    access: impl Into<BitFlags<AccessFs>>,
) -> Result<RulesetCreated, Box<dyn std::error::Error>> {
    match Path::new(path).exists() {
        true => add(rules, Path::new(path), access.into()),
        false => Ok(rules),
    }
}

/// Seccomp: the system refuses these calls from now on, also to everything this process starts. A
/// socket can only be a local one. Without `connect`, a program cannot reach other local services
/// either, such as the one that starts programs for the user (D-Bus and systemd).
fn block_calls(connect: bool) -> Result<(), Box<dyn std::error::Error>> {
    fn refuse(index: u8, comparison: Compare, value: u64) -> seccompiler::Result<SeccompRule> {
        let condition = Condition::new(index, Length::Dword, comparison, value)?;
        Ok(SeccompRule::new(vec![condition])?)
    }
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> = [
        // Would get around this list.
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        // Other processes of this user.
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_pidfd_getfd,
        libc::SYS_pidfd_send_signal,
        libc::SYS_kill,
        libc::SYS_tkill,
        libc::SYS_rt_sigqueueinfo,
        libc::SYS_rt_tgsigqueueinfo,
        // Changes to files that Landlock does not cover, or not on every system.
        libc::SYS_truncate,
        libc::SYS_fchmod,
        libc::SYS_fchmodat,
        libc::SYS_fchmodat2,
        libc::SYS_fchown,
        libc::SYS_fchownat,
        libc::SYS_utimensat,
        libc::SYS_setxattr,
        libc::SYS_lsetxattr,
        libc::SYS_fsetxattr,
        libc::SYS_removexattr,
        libc::SYS_lremovexattr,
        libc::SYS_fremovexattr,
        // The system itself.
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_userfaultfd,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_mount,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        // Attributes set through a structure (Linux 6.13), known by number only.
        463,
        466,
    ]
    .into_iter()
    .map(|call| (call, Vec::new()))
    .collect();
    #[cfg(target_arch = "x86_64")]
    for call in [
        libc::SYS_chmod,
        libc::SYS_chown,
        libc::SYS_lchown,
        libc::SYS_utime,
        libc::SYS_utimes,
        libc::SYS_futimesat,
    ] {
        rules.insert(call, Vec::new());
    }
    if !connect {
        rules.insert(libc::SYS_connect, Vec::new());
        // A program sends a signal to itself when it gives up. To others it may not.
        let this = u64::from(std::process::id());
        rules.insert(libc::SYS_tgkill, vec![refuse(0, Compare::Ne, this)?]);
    }
    // Refused if any of these is true: not a local socket, or not one that needs a connection.
    let kind = 0xf;
    let masked = Compare::MaskedEq(kind);
    let mut sockets = vec![refuse(0, Compare::Ne, libc::AF_UNIX as u64)?];
    for other in (0..=kind).filter(|&other| other != libc::SOCK_STREAM as u64) {
        sockets.push(refuse(1, masked.clone(), other)?);
    }
    rules.insert(libc::SYS_socket, sockets);
    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::EACCES as u32),
        env::consts::ARCH.try_into()?,
    )?;
    let mut program = BpfProgram::try_from(filter)?;
    // On x86-64 every call has a second number, from an old 32-bit mode, which the list does not know.
    if cfg!(target_arch = "x86_64") {
        let step = |code: u32, jf, k| sock_filter {
            code: code as u16,
            jt: 0,
            jf,
            k,
        };
        let second = [
            step(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0),
            step(libc::BPF_JMP | libc::BPF_JGE | libc::BPF_K, 1, 0x4000_0000),
            step(
                libc::BPF_RET | libc::BPF_K,
                0,
                libc::SECCOMP_RET_KILL_PROCESS,
            ),
        ];
        program.splice(0..0, second);
    }
    apply_filter(&program)?;
    Ok(())
}

impl Confined {
    pub fn address(&self) -> Result<Address, Failure> {
        Ok(Address(self.socket.clone()))
    }

    /// In place of a name, which would only tell llama-server what the file is called.
    pub fn model(&self) -> &str {
        &self.model_path
    }

    /// Starts this program again, which gives up more rights and then becomes llama-server.
    pub fn command(&self, setup: &Setup) -> Command {
        let mut command = Command::new(&self.host);
        command
            .env_clear()
            .arg("launch")
            .arg(std::process::id().to_string())
            .arg(self.model.as_raw_fd().to_string())
            .arg(setup.memory_bytes.to_string())
            .arg(&setup.server);
        // The number stays the same in the new process, but Rust would close it there.
        #[allow(unsafe_code)]
        let model = self.model.as_raw_fd();
        #[allow(unsafe_code)]
        // SAFETY: between the two programs this makes one system call and touches no memory.
        unsafe {
            command.pre_exec(move || {
                let model = std::os::fd::BorrowedFd::borrow_raw(model);
                Ok(rustix::io::fcntl_setfd(
                    model,
                    rustix::io::FdFlags::empty(),
                )?)
            });
        }
        command
    }
}

/// Becomes llama-server. Arguments: the host's process number, the number of the open model file, the
/// memory limit, llama-server and its arguments.
pub fn launch(mut arguments: impl Iterator<Item = OsString>) -> ! {
    let mut number = || arguments.next()?.to_str()?.parse::<u64>().ok();
    let (Some(host), Some(model), Some(memory)) = (number(), number(), number()) else {
        exit(1);
    };
    let Some(server) = arguments.next() else {
        exit(1);
    };
    let lock = || -> Result<(), Box<dyn std::error::Error>> {
        // Ends with the host, however that ends. It may be gone already.
        set_parent_process_death_signal(Some(Signal::KILL))?;
        if getppid().map(Pid::as_raw_nonzero).map(|id| id.get() as u64) != Some(host) {
            return Err("alone".into());
        }
        limit(Resource::Data, memory, memory)?;
        block_calls(false)?;
        Ok(())
    };
    if lock().is_err() {
        exit(1);
    }
    #[allow(unsafe_code)]
    // SAFETY: the host left this file open for this process, and nothing else here owns it. It is not
    // closed, because this process becomes another one.
    let model = std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(model as RawFd) });
    if model.metadata().is_err() {
        exit(1);
    }
    let _ = Command::new(server).args(arguments).exec();
    exit(1);
}
