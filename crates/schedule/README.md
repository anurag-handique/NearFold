# Scheduled scans (IDX-13)

Connected to the app in `crates/core/src/automatic.rs`, with one schedule for all folders. The crate only decides when a scan is due. It starts nothing, reads no clock and
touches no file. It is off unless the person switches it on.

## What it decides

| Case | Answer |
|---|---|
| Times passed while the app was closed or the PC slept | One scan, not one for each |
| App just started, or PC just woke | A due scan waits 2 minutes |
| Clocks go back an hour | A daily time that the clock shows twice is used once |
| Clocks go forward an hour | A time that was jumped over happens right after |
| Clock or date set back past the last scan | One scan now, and the record is right again |
| Timed pause and the clock changes | The pause still lasts as long as was asked, from now |
| On battery | Waits, unless the person allows it |
| "Only when I am away" | Waits for so many idle minutes, and `should_stop` says to stop on return. It also waits when the system cannot say how long the PC was idle |
| A scan failed | Next try after an hour |
| The person cancelled it | Not again before the next time |

Quiet hours and full-screen apps are not here: the core's job queue already holds every job for them.

## For the connection

1. Keep `Config` and one `Record` for each folder (or one for all) in `app_settings`, as JSON. Check
   `Config::is_valid` on what comes from an imported file.
2. Keep one `Scheduler` next to each `Record` while the app runs. Call `decide` at least every `look_again` seconds, and store the record
   when `changed` is set.
3. On `Due`, queue an ordinary scan. While it runs, ask `should_stop` every few seconds; if it says so, cancel the
   job and report `Ended::Stopped`. Only do this for scans the schedule started.
4. Call `ended` for every scan of the folder, the person's own too. Call `switched_on` when the person switches the
   schedule on or changes its times.
5. Pass the time as UTC seconds with the current offset from local time. Windows: `GetTimeZoneInformation` or
   `GetLocalTime` against `GetSystemTime`.
6. Idle time comes from the core's `platform/`. Windows: `GetLastInputInfo`. Linux has no single way for every
   desktop, so pass `None` there until one is chosen; "only when I am away" then never starts.

## Limits

- The schedule runs only while the app runs. It does not wake the PC and installs no Windows task.
- A scan that started from a mouse or key press within the last minute is stopped; there is no finer rule.
- Tested with made-up times only, on Linux. Not tried with real sleep, a real clock change or a real battery, and
  not on Windows.
