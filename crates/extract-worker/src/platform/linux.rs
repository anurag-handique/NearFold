use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};
use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, IoSlice, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

pub fn hide_window(_command: &mut Command) {}

/// Rust opens files so that other programs do not inherit them, but a library in the app may not.
pub fn close_inherited_files() -> io::Result<()> {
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

/// Opened again through the open file and not by its path, so it is certainly the same one.
pub fn read_only(file: &File) -> io::Result<File> {
    File::open(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// A core dump holds the program's memory, and some systems offer to send it to their makers.
/// Programs started from here inherit the limit. It is 1 and not 0, because Linux still hands a dump
/// to a crash reporting program at 0 but never at 1.
pub fn no_crash_reports() -> io::Result<()> {
    let none = Rlimit {
        current: Some(1),
        maximum: Some(1),
    };
    setrlimit(Resource::Core, none)?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    Ok(())
}

/// A socket rather than a pipe, because only a socket can carry an open file.
pub struct Pipe(UnixStream);

pub fn start(command: &mut Command) -> io::Result<(Child, Pipe)> {
    let (ours, theirs) = UnixStream::pair()?;
    let child = command.stdin(Stdio::from(OwnedFd::from(theirs))).spawn();
    // `command` still holds the worker's end, and the worker's death would go unnoticed.
    command.stdin(Stdio::null());
    Ok((child?, Pipe(ours)))
}

impl Pipe {
    pub fn send(&mut self, line: &[u8]) -> io::Result<()> {
        self.0.write_all(line)
    }

    pub fn send_file(
        &mut self,
        _worker: &Child,
        file: &File,
        line: impl FnOnce(u64) -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        let line = line(0)?;
        let files = [file.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut beside = SendAncillaryBuffer::new(&mut space);
        if !beside.push(SendAncillaryMessage::ScmRights(&files)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let sent = rustix::io::retry_on_intr(|| {
            sendmsg(
                &self.0,
                &[IoSlice::new(&line)],
                &mut beside,
                SendFlags::NOSIGNAL,
            )
        })?;
        self.0.write_all(&line[sent..])
    }
}

/// A file arrives with the first bytes of its message, so it is here once the message is complete.
pub struct Input {
    files: VecDeque<File>,
}

#[allow(clippy::new_without_default)]
impl Input {
    pub fn new() -> Self {
        Self {
            files: VecDeque::new(),
        }
    }

    pub fn take_file(&mut self, _number: u64) -> Option<File> {
        self.files.pop_front()
    }
}

impl Read for Input {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut beside = RecvAncillaryBuffer::new(&mut space);
        let received = recvmsg(
            io::stdin(),
            &mut [IoSliceMut::new(buffer)],
            &mut beside,
            // Not passed on to the PDF reader.
            RecvFlags::CMSG_CLOEXEC,
        )?;
        for message in beside.drain() {
            if let RecvAncillaryMessage::ScmRights(files) = message {
                self.files.extend(files.map(File::from));
            }
        }
        Ok(received.bytes)
    }
}
