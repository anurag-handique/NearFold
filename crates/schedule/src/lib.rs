//! When a scheduled scan is due (IDX-13). This crate only decides. It starts nothing, reads no clock and
//! touches no file: the app says what time it is and how the PC is doing, and gets an answer.
//!
//! All times are whole seconds since 1970 in UTC. Daily and weekly times are local, so the app also passes
//! the difference between local time and UTC that applies now.

use serde::{Deserialize, Serialize};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;

/// A clock can be this far out, and a record this far "in the future", without meaning that it was changed.
pub const CLOCK_TOLERANCE: i64 = 5 * 60;
/// A longer silence between two looks means the PC slept, the app was closed or the clock jumped.
pub const GAP: i64 = 5 * 60;
/// After the app starts or the PC wakes, a due scan waits this long, so that it does not get in the way.
pub const SETTLE: i64 = 2 * 60;
/// How long a scan that failed waits before the next try.
pub const RETRY_AFTER: i64 = HOUR;
/// Ask again at least this often. A timer set for hours can run late after sleep.
pub const LOOK_EVERY: i64 = 60;
/// A person who touched the mouse or keyboard this recently has come back.
pub const RETURNED_WITHIN: i64 = 60;

/// How often to scan. Off unless the person chooses otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "every", rename_all = "camelCase", deny_unknown_fields)]
pub enum Frequency {
    #[default]
    Off,
    /// So many hours after the last scan, from 1 to 720.
    Hours { hours: u16 },
    /// Once a day, at this local minute of the day.
    Day { minute: u16 },
    /// Once a week. Monday is 0.
    Week { weekday: u8, minute: u16 },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub frequency: Frequency,
    /// Start only when nobody has used the PC for this many minutes, and stop when they come back.
    pub idle_minutes: Option<u16>,
    /// Without it, a due scan waits for mains power.
    pub on_battery: bool,
}

impl Config {
    /// Whether every number is in range. Check what comes from a settings file.
    pub fn is_valid(&self) -> bool {
        let frequency = match self.frequency {
            Frequency::Off => true,
            Frequency::Hours { hours } => (1..=720).contains(&hours),
            Frequency::Day { minute } => minute < 24 * 60,
            Frequency::Week { weekday, minute } => weekday < 7 && minute < 24 * 60,
        };
        frequency
            && self
                .idle_minutes
                .is_none_or(|minutes| (1..=240).contains(&minutes))
    }
}

/// The person's pause.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pause {
    #[default]
    Not,
    UntilResumed,
    For {
        from: i64,
        seconds: i64,
    },
}

/// What has to be remembered between two starts of the app. Store it for each folder, or once for all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Record {
    /// When the last scan that counts ended.
    pub done_at: Option<i64>,
    /// The daily or weekly time it was for, in local seconds. It keeps a time that the clock shows twice,
    /// when clocks go back, from being used twice.
    pub done_slot: Option<i64>,
    /// When the last scan failed, if none has ended well since.
    pub failed_at: Option<i64>,
    pub pause: Pause,
}

/// The time now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub utc: i64,
    /// Local time minus UTC, in seconds. It changes with daylight saving time and travel.
    pub offset: i32,
}

impl Time {
    fn local(self) -> i64 {
        self.utc.saturating_add(i64::from(self.offset))
    }
}

/// How the PC is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surroundings {
    pub on_battery: bool,
    /// Seconds since the last key press or mouse move. `None` when the system cannot say.
    pub idle_seconds: Option<i64>,
}

/// How a scan ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Completed,
    /// The person cancelled it. It is not started again before the next time.
    Cancelled,
    /// Stopped because [`should_stop`] said so, or because the app closed. It stays due.
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Its time has come.
    Time,
    /// A time passed while the app was closed or the PC was off or asleep. One scan makes up for all.
    Missed,
    /// The clock was set back past the last scan, so its date cannot be trusted.
    ClockChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Paused,
    /// The app just started or the PC just woke.
    Settling,
    Battery,
    PersonActive,
    /// Waiting for the person to be away was asked for, and the system cannot say whether they are.
    IdleUnknown,
    RetryLater,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Off,
    /// Start a scan now.
    Due(Why),
    /// A scan is due but has to wait.
    Held(Held),
    /// Nothing is due before this time (UTC). It can move when the offset changes.
    Next(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub decision: Decision,
    /// Ask again after this many seconds, at the latest.
    pub look_again: i64,
    /// The record changed and should be stored.
    pub changed: bool,
}

/// Watches the passing of time, to notice sleep and a jumping clock. Keep one while the app runs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Scheduler {
    looked: Option<i64>,
    steady_since: i64,
    /// A time was passed without the app looking.
    missed: bool,
}

impl Scheduler {
    pub fn decide(
        &mut self,
        config: &Config,
        record: &mut Record,
        time: Time,
        around: Surroundings,
    ) -> Answer {
        let now = time.utc;
        let gap = self
            .looked
            .is_none_or(|looked| now - looked > GAP || looked - now > CLOCK_TOLERANCE);
        if gap {
            self.steady_since = now;
            self.missed = true;
        }
        self.looked = Some(now);

        let changed = reanchor(record, time);
        let answer = |decision, wait: i64| Answer {
            decision,
            look_again: wait.clamp(1, LOOK_EVERY),
            changed,
        };
        if config.frequency == Frequency::Off || !config.is_valid() {
            return answer(Decision::Off, LOOK_EVERY);
        }
        let why = match due(config.frequency, record, time) {
            Ok(why) => why,
            Err(next) => {
                // What comes after this is on time, not missed.
                self.missed = false;
                return answer(Decision::Next(next), next - now);
            }
        };
        let held = |reason| answer(Decision::Held(reason), LOOK_EVERY);
        if paused(record.pause, now) {
            return held(Held::Paused);
        }
        if record
            .failed_at
            .is_some_and(|at| (0..RETRY_AFTER).contains(&(now - at)))
        {
            return held(Held::RetryLater);
        }
        if around.on_battery && !config.on_battery {
            return held(Held::Battery);
        }
        if let Some(minutes) = config.idle_minutes {
            match around.idle_seconds {
                None => return held(Held::IdleUnknown),
                Some(idle) if idle < i64::from(minutes) * 60 => return held(Held::PersonActive),
                Some(_) => {}
            }
        }
        let settled = now - self.steady_since;
        if settled < SETTLE {
            return answer(Decision::Held(Held::Settling), SETTLE - settled);
        }
        let why = match why {
            Why::Time if self.missed => Why::Missed,
            why => why,
        };
        answer(Decision::Due(why), LOOK_EVERY)
    }
}

/// Whether a scan that the schedule started should stop now. It stays due, so report it as
/// [`Ended::Stopped`]. Scans the person started themselves are not for this.
pub fn should_stop(config: &Config, record: &Record, time: Time, around: Surroundings) -> bool {
    paused(record.pause, time.utc)
        || around.on_battery && !config.on_battery
        || config.idle_minutes.is_some()
            && around
                .idle_seconds
                .is_none_or(|idle| idle < RETURNED_WITHIN)
}

/// Records how a scan ended. Also call it for scans the person started, so that the schedule does not
/// repeat one that was just done.
pub fn ended(config: &Config, record: &mut Record, time: Time, how: Ended) {
    match how {
        Ended::Completed | Ended::Cancelled => {
            record.done_at = Some(time.utc);
            record.done_slot = slot(config.frequency, time.local());
            record.failed_at = None;
        }
        Ended::Failed => record.failed_at = Some(time.utc),
        Ended::Stopped => {}
    }
}

/// Call when the person switches the schedule on or changes its times. The first scan then comes at the
/// next time, not at once.
pub fn switched_on(config: &Config, record: &mut Record, time: Time) {
    record.done_at = Some(time.utc);
    record.done_slot = slot(config.frequency, time.local());
    record.failed_at = None;
}

/// Pauses for a while, or until resumed when `seconds` is `None`.
pub fn pause(record: &mut Record, time: Time, seconds: Option<i64>) {
    record.pause = match seconds {
        Some(seconds) => Pause::For {
            from: time.utc,
            seconds,
        },
        None => Pause::UntilResumed,
    };
}

/// Whether the person's pause still lasts.
pub fn is_paused(record: &Record, time: Time) -> bool {
    paused(record.pause, time.utc)
}

pub fn resume(record: &mut Record) {
    record.pause = Pause::Not;
}

fn paused(pause: Pause, now: i64) -> bool {
    match pause {
        Pause::Not => false,
        Pause::UntilResumed => true,
        Pause::For { from, seconds } => now < from.saturating_add(seconds),
    }
}

/// Puts right what a clock set back would otherwise stretch or block, and drops a pause that is over.
fn reanchor(record: &mut Record, time: Time) -> bool {
    let before = *record;
    let now = time.utc;
    if let Pause::For { from, seconds } = record.pause {
        if from > now + CLOCK_TOLERANCE {
            // Still as long as the person asked for, counted from now.
            record.pause = Pause::For { from: now, seconds };
        } else if !paused(record.pause, now) {
            record.pause = Pause::Not;
        }
    }
    if record
        .failed_at
        .is_some_and(|at| at > now + CLOCK_TOLERANCE)
    {
        record.failed_at = None;
    }
    *record != before
}

/// The latest daily or weekly time that is not after `local`.
fn slot(frequency: Frequency, local: i64) -> Option<i64> {
    let (period, first) = match frequency {
        Frequency::Day { minute } => (DAY, i64::from(minute) * 60),
        // 1970 began on a Thursday, so the first Monday was four days later.
        Frequency::Week { weekday, minute } => (
            WEEK,
            (4 + i64::from(weekday)) * DAY + i64::from(minute) * 60,
        ),
        Frequency::Off | Frequency::Hours { .. } => return None,
    };
    Some(first + (local - first).div_euclid(period) * period)
}

/// `Ok` when a scan is due, otherwise when the next one is.
fn due(frequency: Frequency, record: &Record, time: Time) -> Result<Why, i64> {
    let now = time.utc;
    let Some(done) = record.done_at else {
        return Ok(Why::Time);
    };
    let ahead = done > now + CLOCK_TOLERANCE;
    if let Frequency::Hours { hours } = frequency {
        let next = done.saturating_add(i64::from(hours) * HOUR);
        return if ahead {
            Ok(Why::ClockChanged)
        } else if now >= next {
            Ok(Why::Time)
        } else {
            // A clock that is a little back does not make the wait longer than one period.
            Err(next.min(now + i64::from(hours) * HOUR))
        };
    }
    let Some(latest) = slot(frequency, time.local()) else {
        return Ok(Why::Time);
    };
    let period = if matches!(frequency, Frequency::Week { .. }) {
        WEEK
    } else {
        DAY
    };
    // Without a slot the record is from another kind of schedule.
    let used = record
        .done_slot
        .or_else(|| slot(frequency, done + i64::from(time.offset)))
        .unwrap_or(latest - period);
    // Travel moves local time by less than a day. More than that means the date was changed.
    if ahead && used > latest + DAY {
        return Ok(Why::ClockChanged);
    }
    if latest > used {
        Ok(Why::Time)
    } else {
        Err(used + period - i64::from(time.offset))
    }
}
