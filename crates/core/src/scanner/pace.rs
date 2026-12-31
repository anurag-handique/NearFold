//! How hard background work may push. The mode applies to a running job at once, except for the number of
//! threads, which is decided when a job starts.

use crate::platform;
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// In Eco, a thread works for at least this long and then rests for as long as it worked.
const WORK: Duration = Duration::from_millis(20);
const LONGEST_REST: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    Eco,
    Balanced,
    Performance,
}

impl Mode {
    pub fn parse(text: &str) -> Self {
        match text {
            "eco" => Self::Eco,
            "performance" => Self::Performance,
            _ => Self::Balanced,
        }
    }

    pub fn threads(self) -> usize {
        match self {
            Self::Eco => 1,
            // More threads mostly wait for the same drive.
            Self::Balanced => 4,
            Self::Performance => {
                std::thread::available_parallelism().map_or(4, |cores| cores.get().clamp(4, 8))
            }
        }
    }
}

pub struct Pace(AtomicU8);

thread_local! {
    /// The mode this thread last adapted to, and when it last rested.
    static STATE: Cell<Option<(Mode, Instant)>> = const { Cell::new(None) };
}

impl Pace {
    pub fn new(mode: Mode) -> Self {
        Self(AtomicU8::new(mode as u8))
    }

    pub fn set(&self, mode: Mode) {
        self.0.store(mode as u8, Ordering::Relaxed);
    }

    pub fn mode(&self) -> Mode {
        match self.0.load(Ordering::Relaxed) {
            0 => Mode::Eco,
            1 => Mode::Balanced,
            _ => Mode::Performance,
        }
    }

    /// Gives this thread the priority of the mode, and says how long it should rest now.
    pub fn rest(&self) -> Option<Duration> {
        let mode = self.mode();
        let now = Instant::now();
        let since = match STATE.get() {
            Some((known, since)) if known == mode => since,
            _ => {
                platform::set_priority(mode);
                STATE.set(Some((mode, now)));
                now
            }
        };
        let worked = now - since;
        (mode == Mode::Eco && worked >= WORK).then(|| worked.min(LONGEST_REST))
    }

    /// Call after a rest or a pause.
    pub fn rested(&self) {
        if let Some((mode, _)) = STATE.get() {
            STATE.set(Some((mode, Instant::now())));
        }
    }
}
