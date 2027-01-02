//! Decides what is worth a notification from the system, and what it may say. One is made for each run of
//! the queue, however many jobs were in it.

use crate::platform;
use crate::settings;
use crate::types::JobKind;
use rusqlite::Connection;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// A shorter run is over before anyone looks away.
const LONG: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub text: String,
    pub silent: bool,
}

/// Gets each notice. It must return at once.
pub type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

/// Shows a notice with the system. `on_click` runs if the person chooses it; Linux never calls it.
pub fn show_notice(notice: Notice, on_click: impl FnOnce() + Send + 'static) {
    platform::show_notice(notice.title, notice.text, notice.silent, Box::new(on_click));
}

/// How one job ended.
pub struct Ended {
    pub kind: JobKind,
    pub state: String,
    /// The last part of the folder's path; empty when the job is about every folder.
    name: String,
    files: i64,
    /// Items that could not be read, beyond those of the last finished scan of the same folder.
    unread: i64,
    took: Duration,
    /// It started by itself and would tell the same again and again: a watched folder, or a drive that is
    /// away.
    repeats: bool,
}

impl Ended {
    pub fn is_worth_telling(&self) -> bool {
        !self.repeats
    }

    pub fn is_finished_scan(&self) -> bool {
        self.kind == JobKind::Scan && self.state == "completed"
    }

    pub fn may_have_new_text(&self) -> bool {
        matches!(self.kind, JobKind::Scan | JobKind::Texts) && self.state == "completed"
    }

    pub fn load(connection: &Connection, job: i64, took: Duration) -> rusqlite::Result<Self> {
        let unread = "(SELECT count(*) FROM scan_errors e WHERE e.job_id = ? AND e.reason IN
                       ('permission_denied', 'unreadable'))";
        connection.query_row(
            &format!(
                "SELECT j.kind, j.state, r.path, j.files_seen, {}, {}, 
                        j.origin = 'watch' OR j.origin = 'schedule' AND r.status = 'unavailable'
                 FROM scan_jobs j JOIN scan_roots r ON r.id = j.root_id WHERE j.id = ?1",
                unread.replace('?', "j.id"),
                unread.replace(
                    '?',
                    "(SELECT max(p.id) FROM scan_jobs p WHERE p.root_id = j.root_id
                          AND p.kind = 'scan' AND p.state = 'completed' AND p.id < j.id)"
                ),
            ),
            [job],
            |row| {
                let kind = JobKind::parse(&row.get::<_, String>(0)?).unwrap_or(JobKind::Scan);
                let path: String = row.get(2)?;
                let more = row.get::<_, i64>(4)? - row.get::<_, i64>(5)?;
                let scan = kind == JobKind::Scan;
                Ok(Self {
                    kind,
                    state: row.get(1)?,
                    name: match Path::new(&path).file_name() {
                        Some(name) if scan => name.to_string_lossy().into_owned(),
                        None if scan => path,
                        _ => String::new(),
                    },
                    files: row.get(3)?,
                    unread: if scan { more.max(0) } else { 0 },
                    took,
                    repeats: row.get(6)?,
                })
            },
        )
    }
}

struct Choices {
    done: bool,
    problems: bool,
    names: bool,
}

/// Uses the defaults when the settings cannot be read, as with a damaged index.
pub fn make(connection: &Connection, ended: &[Ended], damaged: bool) -> Option<Notice> {
    let on = |key, usual| settings::is_on(connection, key).unwrap_or(usual);
    let choices = Choices {
        done: on(settings::NOTIFY_DONE, false),
        problems: on(settings::NOTIFY_PROBLEMS, true),
        names: on(settings::NOTIFY_NAMES, false),
    };
    if settings::no_notices_now(connection).unwrap_or(false) {
        return None;
    }
    compose(ended, damaged, &choices).map(|notice| Notice {
        silent: !on(settings::NOTIFY_SOUND, true),
        ..notice
    })
}

fn compose(ended: &[Ended], damaged: bool, choices: &Choices) -> Option<Notice> {
    let notice = |title: String, text: String| {
        Some(Notice {
            title,
            text,
            silent: false,
        })
    };
    let named = |one: &Ended| choices.names && !one.name.is_empty();
    if choices.problems {
        if damaged {
            return notice(
                "The index is damaged".into(),
                "Your files are not affected. Open Neofile to rebuild it.".into(),
            );
        }
        let failed: Vec<_> = ended.iter().filter(|one| one.state == "failed").collect();
        if let [first, rest @ ..] = &failed[..] {
            let title = match first.kind {
                _ if !rest.is_empty() => format!("{} jobs could not finish", failed.len()),
                JobKind::Copies => "Finding copies could not finish".into(),
                JobKind::Moves => "Moving files could not finish".into(),
                JobKind::Scan if named(first) => {
                    format!("The scan of {} could not finish", first.name)
                }
                JobKind::Scan => "A scan could not finish".into(),
                JobKind::Texts => "Reading documents could not finish".into(),
                JobKind::Meaning => "Preparing search by meaning could not finish".into(),
            };
            return notice(title, "Open Activity in Neofile to see why.".into());
        }
        let unread: Vec<_> = ended
            .iter()
            .filter(|one| one.state == "completed" && one.unread > 0)
            .collect();
        if let [first, rest @ ..] = &unread[..] {
            let count = unread.iter().map(|one| one.unread).sum();
            let items = if count == 1 { "item" } else { "items" };
            let place = if rest.is_empty() && named(first) {
                format!(" in {}", first.name)
            } else {
                String::new()
            };
            return notice(
                "A scan needs your attention".into(),
                format!("{} {items}{place} could not be read.", grouped(count)),
            );
        }
    }
    let done: Vec<_> = ended
        .iter()
        .filter(|one| one.state == "completed")
        .collect();
    if !choices.done || ended.iter().map(|one| one.took).sum::<Duration>() < LONG {
        return None;
    }
    let scans: Vec<_> = done
        .iter()
        .filter(|one| one.kind == JobKind::Scan)
        .collect();
    match &scans[..] {
        [] if done.is_empty() => None,
        [] => notice(
            "Finished looking for copies".into(),
            "Open Storage in Neofile to see them.".into(),
        ),
        [first, rest @ ..] => {
            let files = scans.iter().map(|one| one.files).sum();
            let place = if rest.is_empty() && named(first) {
                format!(" in {}", first.name)
            } else {
                String::new()
            };
            notice(
                "Scan finished".into(),
                format!("{} files{place} are ready to search.", grouped(files)),
            )
        }
    }
}

/// 48210 as "48,210".
fn grouped(number: i64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(kind: JobKind, state: &str, unread: i64, seconds: u64) -> Ended {
        Ended {
            kind,
            state: state.into(),
            name: if kind == JobKind::Scan {
                "Secret plans"
            } else {
                ""
            }
            .into(),
            files: 48_210,
            unread,
            took: Duration::from_secs(seconds),
            repeats: false,
        }
    }

    fn say(ended: &[Ended], done: bool, problems: bool, names: bool) -> Option<String> {
        let choices = Choices {
            done,
            problems,
            names,
        };
        compose(ended, false, &choices).map(|notice| format!("{}: {}", notice.title, notice.text))
    }

    #[test]
    fn names_are_hidden_unless_allowed() {
        for state in ["completed", "failed"] {
            for unread in [0, 3] {
                let ended = [job(JobKind::Scan, state, unread, 90)];
                let hidden = say(&ended, true, true, false).unwrap();
                assert!(!hidden.contains("Secret"), "{hidden}");
                assert!(
                    say(&ended, true, true, true)
                        .unwrap()
                        .contains("Secret plans")
                );
            }
        }
    }

    #[test]
    fn each_choice_is_respected_and_short_or_cancelled_work_is_quiet() {
        let long = [job(JobKind::Scan, "completed", 0, 60)];
        assert_eq!(
            say(&long, true, true, false).unwrap(),
            "Scan finished: 48,210 files are ready to search."
        );
        assert_eq!(say(&long, false, true, false), None);
        assert_eq!(
            say(&[job(JobKind::Scan, "completed", 0, 59)], true, true, true),
            None
        );
        assert_eq!(
            say(&[job(JobKind::Scan, "cancelled", 0, 90)], true, true, true),
            None
        );
        let failed = [job(JobKind::Scan, "failed", 0, 1)];
        assert!(say(&failed, false, true, false).is_some());
        assert_eq!(say(&failed, true, false, true), None);
        assert_eq!(say(&[], true, true, true), None);
    }

    #[test]
    fn several_jobs_make_one_notice_and_problems_come_first() {
        let ended = [
            job(JobKind::Scan, "completed", 0, 90),
            job(JobKind::Scan, "failed", 0, 1),
            job(JobKind::Copies, "failed", 0, 1),
        ];
        assert!(
            say(&ended, true, true, true)
                .unwrap()
                .starts_with("2 jobs could not finish")
        );
        let copies = [job(JobKind::Copies, "completed", 0, 90)];
        assert!(say(&copies, true, true, true).unwrap().contains("copies"));
    }
}
