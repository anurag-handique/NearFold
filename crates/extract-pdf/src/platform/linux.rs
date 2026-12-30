use rustix::process::{
    DumpableBehavior, Pid, Resource, Rlimit, prlimit, set_dumpable_behavior, setrlimit,
};
use std::io;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

pub fn hide_window(_command: &mut Command) {}

/// A core dump holds the program's memory, and some systems offer to send it to their makers.
/// Programs started from here inherit the limit. It is 1 and not 0, because Linux still hands a dump
/// to a crash reporting program at 0 but never at 1.
pub fn no_crash_reports(_tesseract: Option<&Path>) -> io::Result<()> {
    let none = Rlimit {
        current: Some(1),
        maximum: Some(1),
    };
    setrlimit(Resource::Core, none)?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable)?;
    Ok(())
}

pub struct Limits;

/// `time` is processor time, in case this process cannot stop the program itself.
pub fn confine(child: &Child, memory_bytes: u64, time: Duration) -> io::Result<Limits> {
    let pid = i32::try_from(child.id())
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let limit = |value| Rlimit {
        current: Some(value),
        maximum: Some(value),
    };
    prlimit(Some(pid), Resource::As, limit(memory_bytes))?;
    prlimit(Some(pid), Resource::Cpu, limit(time.as_secs() + 2))?;
    Ok(Limits)
}
