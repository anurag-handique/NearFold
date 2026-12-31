use nearfold_schedule::*;

const H: i64 = 3600;
const D: i64 = 24 * H;
/// Monday 4 January 2027, 00:00 UTC.
const MONDAY: i64 = 1_799_020_800;

const HERE: Surroundings = Surroundings {
    on_battery: false,
    idle_seconds: Some(0),
};

fn at(utc: i64) -> Time {
    Time { utc, offset: 0 }
}

fn every(frequency: Frequency) -> Config {
    Config {
        frequency,
        ..Config::default()
    }
}

const DAILY_AT_9: Frequency = Frequency::Day { minute: 9 * 60 };

/// A scheduler that has been looking for long enough to have settled, as of `utc`.
fn running(config: &Config, record: Record, utc: i64) -> Scheduler {
    let mut scheduler = Scheduler::default();
    let mut scratch = record;
    for step in (0..=SETTLE).rev().step_by(60) {
        scheduler.decide(config, &mut scratch, at(utc - step), HERE);
    }
    scheduler
}

fn decide(config: &Config, record: &mut Record, time: Time, around: Surroundings) -> Decision {
    let mut scheduler = running(config, *record, time.utc - 60);
    scheduler.decide(config, record, time, around).decision
}

/// A record as it is after the schedule was switched on at `utc`.
fn on_since(config: &Config, utc: i64) -> Record {
    let mut record = Record::default();
    switched_on(config, &mut record, at(utc));
    record
}

#[test]
fn off_by_default_and_when_numbers_are_out_of_range() {
    let mut record = Record::default();
    assert_eq!(
        decide(&Config::default(), &mut record, at(MONDAY), HERE),
        Decision::Off
    );
    for bad in [
        every(Frequency::Hours { hours: 0 }),
        every(Frequency::Day { minute: 1440 }),
        every(Frequency::Week {
            weekday: 7,
            minute: 0,
        }),
        Config {
            idle_minutes: Some(0),
            ..every(DAILY_AT_9)
        },
    ] {
        assert!(!bad.is_valid());
        assert_eq!(decide(&bad, &mut record, at(MONDAY), HERE), Decision::Off);
    }
}

#[test]
fn switching_on_waits_for_the_next_time() {
    let config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY + 10 * H);
    assert_eq!(
        decide(&config, &mut record, at(MONDAY + 11 * H), HERE),
        Decision::Next(MONDAY + D + 9 * H)
    );
    assert_eq!(
        decide(&config, &mut record, at(MONDAY + D + 9 * H), HERE),
        Decision::Due(Why::Time)
    );
}

#[test]
fn weekly_and_hourly_times() {
    // Wednesday 18:30.
    let weekly = every(Frequency::Week {
        weekday: 2,
        minute: 18 * 60 + 30,
    });
    let mut record = on_since(&weekly, MONDAY);
    let wednesday = MONDAY + 2 * D + 18 * H + 30 * 60;
    assert_eq!(
        decide(&weekly, &mut record, at(MONDAY + D), HERE),
        Decision::Next(wednesday)
    );
    assert_eq!(
        decide(&weekly, &mut record, at(wednesday), HERE),
        Decision::Due(Why::Time)
    );
    ended(&weekly, &mut record, at(wednesday + 60), Ended::Completed);
    assert_eq!(
        decide(&weekly, &mut record, at(wednesday + H), HERE),
        Decision::Next(wednesday + 7 * D)
    );

    let hourly = every(Frequency::Hours { hours: 6 });
    let mut record = on_since(&hourly, MONDAY);
    assert_eq!(
        decide(&hourly, &mut record, at(MONDAY + 5 * H), HERE),
        Decision::Next(MONDAY + 6 * H)
    );
    assert_eq!(
        decide(&hourly, &mut record, at(MONDAY + 6 * H), HERE),
        Decision::Due(Why::Time)
    );
}

#[test]
fn many_missed_times_make_one_scan_after_settling() {
    let config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY);
    let back = MONDAY + 5 * D + 12 * H;

    let mut scheduler = Scheduler::default();
    let first = scheduler.decide(&config, &mut record, at(back), HERE);
    assert_eq!(first.decision, Decision::Held(Held::Settling));
    assert_eq!(first.look_again, LOOK_EVERY);
    scheduler.decide(&config, &mut record, at(back + 60), HERE);
    let settled = scheduler.decide(&config, &mut record, at(back + SETTLE), HERE);
    assert_eq!(settled.decision, Decision::Due(Why::Missed));

    ended(&config, &mut record, at(back + 200), Ended::Completed);
    let after = scheduler.decide(&config, &mut record, at(back + 240), HERE);
    assert_eq!(after.decision, Decision::Next(MONDAY + 6 * D + 9 * H));
}

#[test]
fn sleep_is_noticed_as_a_gap() {
    let config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY);
    let mut scheduler = running(&config, record, MONDAY + 8 * H);
    // Asleep from 08:00 to 14:00.
    let woke = MONDAY + 14 * H;
    assert_eq!(
        scheduler
            .decide(&config, &mut record, at(woke), HERE)
            .decision,
        Decision::Held(Held::Settling)
    );
    scheduler.decide(&config, &mut record, at(woke + 60), HERE);
    assert_eq!(
        scheduler
            .decide(&config, &mut record, at(woke + SETTLE), HERE)
            .decision,
        Decision::Due(Why::Missed)
    );
}

#[test]
fn a_time_reached_while_looking_is_not_missed() {
    let config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY);
    let nine = MONDAY + 9 * H;
    let mut scheduler = running(&config, record, nine - 60);
    assert_eq!(
        scheduler
            .decide(&config, &mut record, at(nine), HERE)
            .decision,
        Decision::Due(Why::Time)
    );
}

#[test]
fn clocks_going_back_an_hour_do_not_scan_twice() {
    let config = every(Frequency::Day {
        minute: 2 * 60 + 30,
    });
    // Local time is UTC+1 before the change and UTC+0 after it.
    let before = Time {
        utc: MONDAY + 90 * 60,
        offset: 3600,
    };
    let mut record = on_since(&config, MONDAY - D + 12 * H);
    assert_eq!(
        decide(&config, &mut record, before, HERE),
        Decision::Due(Why::Time)
    );
    ended(&config, &mut record, before, Ended::Completed);
    // The clock shows 02:30 again, one real hour later.
    let again = at(MONDAY + 150 * 60);
    assert_eq!(
        decide(&config, &mut record, again, HERE),
        Decision::Next(MONDAY + D + 150 * 60)
    );
}

#[test]
fn a_time_skipped_by_clocks_going_forward_still_happens() {
    let config = every(Frequency::Day {
        minute: 2 * 60 + 30,
    });
    let mut record = on_since(&config, MONDAY - D + 12 * H);
    // 03:00 local, the first minute after the clock jumped over 02:30.
    let after = Time {
        utc: MONDAY + 2 * H,
        offset: 3600,
    };
    assert_eq!(
        decide(&config, &mut record, after, HERE),
        Decision::Due(Why::Time)
    );
}

#[test]
fn travelling_west_waits_and_does_not_count_as_a_changed_clock() {
    let config = every(DAILY_AT_9);
    let mut record = Record::default();
    // Scanned at 09:00 at UTC+10, then flown to UTC-8.
    let east = Time {
        utc: MONDAY - H,
        offset: 10 * 3600,
    };
    ended(&config, &mut record, east, Ended::Completed);
    let west = Time {
        utc: MONDAY + 12 * H,
        offset: -8 * 3600,
    };
    // 04:00 on Monday there: Monday 09:00 was already used.
    assert_eq!(
        decide(&config, &mut record, west, HERE),
        Decision::Next(MONDAY + D + 17 * H)
    );
}

#[test]
fn a_clock_set_back_far_does_not_stop_scans() {
    for frequency in [DAILY_AT_9, Frequency::Hours { hours: 4 }] {
        let config = every(frequency);
        // The last scan was "next month", when the clock was wrong.
        let mut record = on_since(&config, MONDAY + 30 * D);
        assert_eq!(
            decide(&config, &mut record, at(MONDAY), HERE),
            Decision::Due(Why::ClockChanged)
        );
        ended(&config, &mut record, at(MONDAY), Ended::Completed);
        assert!(matches!(
            decide(&config, &mut record, at(MONDAY + 60), HERE),
            Decision::Next(_)
        ));
    }
}

#[test]
fn a_timed_pause_keeps_its_length_when_the_clock_changes() {
    let config = every(Frequency::Hours { hours: 1 });
    let mut record = on_since(&config, MONDAY - 2 * H);
    pause(&mut record, at(MONDAY), Some(H));
    assert_eq!(
        decide(&config, &mut record, at(MONDAY + 60), HERE),
        Decision::Held(Held::Paused)
    );
    // The clock goes back a day: one hour from now, not twenty-five.
    let earlier = MONDAY - D;
    let mut scheduler = Scheduler::default();
    let answer = scheduler.decide(&config, &mut record, at(earlier), HERE);
    assert!(answer.changed);
    assert_eq!(
        record.pause,
        Pause::For {
            from: earlier,
            seconds: H
        }
    );
    assert_ne!(
        decide(&config, &mut record, at(earlier + H), HERE),
        Decision::Held(Held::Paused)
    );
    assert_eq!(record.pause, Pause::Not);
}

#[test]
fn a_pause_until_resumed_lasts() {
    let config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY);
    pause(&mut record, at(MONDAY), None);
    let late = at(MONDAY + 40 * D);
    assert_eq!(
        decide(&config, &mut record, late, HERE),
        Decision::Held(Held::Paused)
    );
    assert!(should_stop(&config, &record, late, HERE));
    resume(&mut record);
    assert!(matches!(
        decide(&config, &mut record, late, HERE),
        Decision::Due(_)
    ));
}

#[test]
fn battery_holds_unless_allowed() {
    let mut config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY);
    let time = at(MONDAY + 9 * H);
    let battery = Surroundings {
        on_battery: true,
        ..HERE
    };
    assert_eq!(
        decide(&config, &mut record, time, battery),
        Decision::Held(Held::Battery)
    );
    assert!(should_stop(&config, &record, time, battery));
    config.on_battery = true;
    assert_eq!(
        decide(&config, &mut record, time, battery),
        Decision::Due(Why::Time)
    );
    assert!(!should_stop(&config, &record, time, battery));
}

#[test]
fn idle_time_scans_start_when_away_and_stop_on_return() {
    let config = Config {
        idle_minutes: Some(10),
        ..every(DAILY_AT_9)
    };
    let mut record = on_since(&config, MONDAY);
    let time = at(MONDAY + 9 * H);
    let idle = |idle_seconds| Surroundings {
        idle_seconds,
        ..HERE
    };
    assert_eq!(
        decide(&config, &mut record, time, idle(Some(599))),
        Decision::Held(Held::PersonActive)
    );
    assert_eq!(
        decide(&config, &mut record, time, idle(None)),
        Decision::Held(Held::IdleUnknown)
    );
    assert_eq!(
        decide(&config, &mut record, time, idle(Some(600))),
        Decision::Due(Why::Time)
    );
    assert!(!should_stop(&config, &record, time, idle(Some(600))));
    assert!(should_stop(&config, &record, time, idle(Some(3))));
    // Stopped, so still due.
    ended(&config, &mut record, time, Ended::Stopped);
    assert_eq!(
        decide(&config, &mut record, time, idle(Some(900))),
        Decision::Due(Why::Time)
    );
    // Without the idle option, a person at the PC changes nothing.
    assert!(!should_stop(
        &every(DAILY_AT_9),
        &record,
        time,
        idle(Some(0))
    ));
}

#[test]
fn a_failed_scan_waits_and_a_cancelled_one_is_not_repeated() {
    let config = every(DAILY_AT_9);
    let mut record = on_since(&config, MONDAY);
    let nine = MONDAY + 9 * H;
    ended(&config, &mut record, at(nine), Ended::Failed);
    assert_eq!(
        decide(&config, &mut record, at(nine + 60), HERE),
        Decision::Held(Held::RetryLater)
    );
    assert!(matches!(
        decide(&config, &mut record, at(nine + RETRY_AFTER), HERE),
        Decision::Due(_)
    ));
    ended(
        &config,
        &mut record,
        at(nine + RETRY_AFTER),
        Ended::Cancelled,
    );
    assert_eq!(
        decide(&config, &mut record, at(nine + 2 * H), HERE),
        Decision::Next(nine + D)
    );
}

#[test]
fn what_is_stored_comes_back() {
    let config = Config {
        frequency: Frequency::Week {
            weekday: 5,
            minute: 60,
        },
        idle_minutes: Some(15),
        on_battery: true,
    };
    let text = serde_json::to_string(&config).unwrap();
    assert_eq!(serde_json::from_str::<Config>(&text).unwrap(), config);
    assert_eq!(
        serde_json::from_str::<Config>("{}").unwrap(),
        Config::default()
    );
    assert!(serde_json::from_str::<Config>(r#"{"run":"cmd"}"#).is_err());

    let mut record = on_since(&config, MONDAY);
    pause(&mut record, at(MONDAY), Some(60));
    let text = serde_json::to_string(&record).unwrap();
    assert_eq!(serde_json::from_str::<Record>(&text).unwrap(), record);
}
