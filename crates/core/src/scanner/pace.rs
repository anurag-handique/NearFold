//! How hard background work may push, and when it has to wait. The mode applies to a running job at once, except for the number of
//! threads, which is decided when a job starts.

use super::lock;
use crate::platform;
use crate::types::Hold;
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// In Eco, a thread works for at least this long and then rests for as long as it worked.
const WORK: Duration = Duration::from_millis(20);
const LONGEST_REST: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// What background work should know about the PC right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surroundings {
    pub on_battery: bool,
    /// A game, a film or a presentation fills the screen.
    pub full_screen: bool,
    /// Local time in minutes since midnight.
    pub minute: u16,
}

/// Finds that out. It must be quick; it is asked at most once a second, and only while a job runs.
pub type LookAround = Arc<dyn Fn() -> Surroundings + Send + Sync>;

/// What the person chose for background work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub mode: Mode,
    pub eco_on_battery: bool,
    pub pause_full_screen: bool,
    /// First and last minute of the day. The end can be on the next day.
    pub quiet: Option<(u16, u16)>,
}

impl Limits {
    fn hold(&self, around: Surroundings) -> Option<Hold> {
        let quiet = self.quiet.is_some_and(|(start, end)| {
            let (from_start, length) = (
                (around.minute + DAY - start) % DAY,
                (end + DAY - start) % DAY,
            );
            from_start < length
        });
        if quiet {
            Some(Hold::QuietHours)
        } else if self.pause_full_screen && around.full_screen {
            Some(Hold::FullScreen)
        } else {
            None
        }
    }
}

const DAY: u16 = 24 * 60;
/// How often a job looks around, and a held one looks whether it may go on.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);

struct Now {
    limits: Limits,
    mode: Mode,
    looked: Option<Instant>,
    hold: Option<Hold>,
    /// The person let work go on in spite of this, until it is over.
    passed: Option<Hold>,
}

pub struct Pace {
    look: Option<LookAround>,
    now: Mutex<Now>,
}

thread_local! {
    /// The mode this thread last adapted to, and when it last rested.
    static STATE: Cell<Option<(Mode, Instant)>> = const { Cell::new(None) };
}

impl Pace {
    /// Without a way to look around, only the mode counts.
    pub fn new(limits: Limits, look: Option<LookAround>) -> Self {
        let now = Now {
            limits,
            mode: limits.mode,
            looked: None,
            hold: None,
            passed: None,
        };
        Self {
            look,
            now: Mutex::new(now),
        }
    }

    pub fn set(&self, limits: Limits) {
        let mut now = lock(&self.now);
        now.limits = limits;
        now.mode = limits.mode;
        now.looked = None;
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        let mut now = lock(&self.now);
        if let Some(look) = &self.look
            && now
                .looked
                .is_none_or(|looked| looked.elapsed() >= LOOK_EVERY)
        {
            let around = look();
            let eco = now.limits.eco_on_battery && around.on_battery;
            now.mode = if eco { Mode::Eco } else { now.limits.mode };
            now.hold = now.limits.hold(around);
            if now.passed != now.hold {
                now.passed = None;
            }
            now.looked = Some(Instant::now());
        }
        now
    }

    /// How the PC is doing now, if that can be told.
    pub fn around(&self) -> Option<Surroundings> {
        self.look.as_ref().map(|look| look())
    }

    pub fn mode(&self) -> Mode {
        self.now().mode
    }

    /// Why work has to wait now.
    pub fn hold(&self) -> Option<Hold> {
        let now = self.now();
        now.hold.filter(|hold| now.passed != Some(*hold))
    }

    pub fn let_through(&self) {
        let mut now = self.now();
        now.passed = now.hold;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_can_go_past_midnight() {
        let held = |quiet, minute| {
            let limits = Limits {
                mode: Mode::Balanced,
                eco_on_battery: true,
                pause_full_screen: true,
                quiet,
            };
            let around = Surroundings {
                on_battery: false,
                full_screen: false,
                minute,
            };
            limits.hold(around).is_some()
        };
        let day = Some((9 * 60, 18 * 60));
        let night = Some((22 * 60, 7 * 60));
        for (minute, by_day, by_night) in [
            (0, false, true),
            (7 * 60 - 1, false, true),
            (7 * 60, false, false),
            (9 * 60, true, false),
            (18 * 60 - 1, true, false),
            (18 * 60, false, false),
            (22 * 60, false, true),
            (DAY - 1, false, true),
        ] {
            assert_eq!(held(day, minute), by_day, "{minute}");
            assert_eq!(held(night, minute), by_night, "{minute}");
            assert!(!held(None, minute));
        }
    }

    #[test]
    fn on_battery_every_mode_is_eco_unless_that_is_switched_off() {
        for (on_battery, eco_on_battery, expected) in [
            (true, true, Mode::Eco),
            (true, false, Mode::Performance),
            (false, true, Mode::Performance),
        ] {
            let limits = Limits {
                mode: Mode::Performance,
                eco_on_battery,
                pause_full_screen: true,
                quiet: None,
            };
            let around = Surroundings {
                on_battery,
                full_screen: false,
                minute: 0,
            };
            let pace = Pace::new(limits, Some(Arc::new(move || around)));
            assert_eq!(pace.mode(), expected);
            assert_eq!(pace.hold(), None);
        }
    }
}
