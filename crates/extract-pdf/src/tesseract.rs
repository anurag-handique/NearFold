//! Runs the Tesseract program on one picture. As its own process it can be stopped at any moment, and
//! a crash in it costs one page.

use crate::Ocr;
use crate::image::Picture;
use crate::platform;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Far more than any page needs.
const MAX_OUTPUT: u64 = 64 * 1024 * 1024;

/// Below this confidence a page is tried in the other directions. Upright pages in the tests score
/// above 70, sideways ones that Tesseract missed below 40.
const DOUBTFUL: f32 = 50.0;

/// Below this confidence a photo counts as one without text. In the tests, photographed and shown text
/// scores above 90, and what is seen in photos without any below 40.
const SURE: f32 = 60.0;

pub enum Outcome {
    /// `text` is empty when no letters were found.
    Read {
        text: String,
        confidence: f32,
    },
    Late,
    Failed,
}

/// The Tesseract that is running, so that [`stop`] can reach it from another thread.
static RUNNING: Mutex<State> = Mutex::new(State::Idle);

enum State {
    Idle,
    Busy(Child),
    /// Nothing may start any more.
    Closed,
}

fn state() -> MutexGuard<'static, State> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ends a running Tesseract for good. Called just before this process ends.
pub fn stop() {
    let mut state = state();
    if let State::Busy(child) = &mut *state {
        end(child);
    }
    *state = State::Closed;
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

impl Ocr {
    pub(crate) fn is_valid(&self, worker: &Path) -> bool {
        // Links are followed first, so a link in our folder cannot lead to another program.
        let own = || {
            let folder = worker.parent()?.canonicalize().ok()?;
            Some(self.program.canonicalize().ok()?.starts_with(folder))
        };
        let code = |language: &String| {
            !language.is_empty()
                && language
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        };
        self.program.is_absolute()
            && self.data.is_absolute()
            && !self.languages.is_empty()
            && self.languages.iter().all(code)
            && self.temporary.is_absolute()
            && own() == Some(true)
    }
}

/// What Tesseract may use besides time.
pub struct Place<'a> {
    pub scratch: &'a Path,
    pub memory_bytes: u64,
}

/// Reads a picture. When the result looks like nonsense, the page may be sideways without Tesseract
/// noticing, so the other directions are tried in the time that is left.
pub fn read(ocr: &Ocr, place: &Place, picture: Picture, time: Duration) -> Outcome {
    let end_time = Instant::now() + time;
    let mut best = read_once(ocr, place, &picture, layout(ocr), end_time);
    let mut picture = picture;
    for _ in 0..3 {
        let Outcome::Read { confidence, .. } = best else {
            break;
        };
        if confidence >= DOUBTFUL {
            break;
        }
        picture = picture.turned();
        match read_once(ocr, place, &picture, "3", end_time) {
            Outcome::Read {
                text,
                confidence: other,
            } if other > confidence => {
                best = Outcome::Read {
                    text,
                    confidence: other,
                };
            }
            Outcome::Read { .. } => {}
            Outcome::Late | Outcome::Failed => break,
        }
    }
    best
}

/// Reads a photo. Most photos hold no text at all, and what Tesseract sees in leaves or gravel looks like
/// nonsense, so a doubtful result counts as no text. The other directions are not tried, for the same reason.
pub fn read_photo(ocr: &Ocr, place: &Place, picture: &Picture, time: Duration) -> Outcome {
    match read_once(ocr, place, picture, layout(ocr), Instant::now() + time) {
        Outcome::Read { confidence, .. } if confidence < SURE => Outcome::Read {
            text: String::new(),
            confidence,
        },
        outcome => outcome,
    }
}

/// 1 finds the direction of the text first, which needs its own data file; 3 does not.
fn layout(ocr: &Ocr) -> &'static str {
    if ocr.data.join("osd.traineddata").is_file() {
        "1"
    } else {
        "3"
    }
}

fn read_once(
    ocr: &Ocr,
    place: &Place,
    picture: &Picture,
    layout: &str,
    end_time: Instant,
) -> Outcome {
    let mut command = Command::new(&ocr.program);
    command
        .args(["stdin", "stdout", "--tessdata-dir"])
        .arg(&ocr.data)
        .args(["-l", &ocr.languages.join("+"), "--psm", layout])
        .args(["--dpi", &picture.dpi.to_string()])
        .args(["-c", "tessedit_create_tsv=1"])
        // More threads make one page little faster and the computer much busier.
        .env("OMP_THREAD_LIMIT", "1")
        // The version tested makes no temporary files on Linux. Elsewhere its picture library can.
        .current_dir(place.scratch)
        .env("TMPDIR", place.scratch)
        .env("TMP", place.scratch)
        .env("TEMP", place.scratch)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    platform::hide_window(&mut command);

    let left = end_time.saturating_duration_since(Instant::now());
    let (stdin, stdout, limits) = {
        let mut state = state();
        if matches!(*state, State::Closed) {
            return Outcome::Failed;
        }
        let Ok(mut child) = command.spawn() else {
            return Outcome::Failed;
        };
        // In place before Tesseract is given the picture.
        let limits = platform::confine(&child, place.memory_bytes, left);
        let pipes = (child.stdin.take(), child.stdout.take());
        *state = State::Busy(child);
        (pipes.0, pipes.1, limits)
    };
    let (Some(mut stdin), Some(stdout), Ok(_limits)) = (stdin, stdout, limits) else {
        finish(true);
        return Outcome::Failed;
    };

    thread::scope(|scope| {
        scope.spawn(move || {
            let header = format!("P5\n{} {}\n255\n", picture.width, picture.height);
            let _ = stdin
                .write_all(header.as_bytes())
                .and_then(|()| stdin.write_all(&picture.grey));
        });
        let output = scope.spawn(move || {
            let mut output = Vec::new();
            stdout
                .take(MAX_OUTPUT)
                .read_to_end(&mut output)
                .map(|_| output)
        });
        // Its output ends when it does, and a stuck one is stopped, so both threads always end.
        while !output.is_finished() {
            if Instant::now() >= end_time {
                finish(true);
                return Outcome::Late;
            }
            thread::sleep(Duration::from_millis(5));
        }
        // It may close its output and still not end.
        while !has_ended() {
            if Instant::now() >= end_time {
                finish(true);
                return Outcome::Late;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let ended_well = finish(false);
        match output.join() {
            Ok(Ok(output)) if ended_well => {
                let (text, confidence) = words(&String::from_utf8_lossy(&output));
                Outcome::Read { text, confidence }
            }
            _ => Outcome::Failed,
        }
    })
}

fn has_ended() -> bool {
    match &mut *state() {
        State::Busy(child) => !matches!(child.try_wait(), Ok(None)),
        State::Idle | State::Closed => true,
    }
}

/// Collects the finished process, or kills it. Returns whether it reported success.
fn finish(kill: bool) -> bool {
    let mut state = state();
    let State::Busy(child) = &mut *state else {
        return false;
    };
    if kill {
        let _ = child.kill();
    }
    let ended_well = child.wait().is_ok_and(|status| status.success());
    *state = State::Idle;
    ended_well
}

/// Rebuilds lines from Tesseract's table, which has one row for each word:
/// level, page, block, paragraph, line, word, left, top, width, height, confidence, text.
/// The confidence is the average over all letters.
fn words(table: &str) -> (String, f32) {
    let mut text = String::new();
    let mut place = None;
    let (mut sum, mut letters) = (0.0, 0.0);
    for row in table.lines() {
        let cells: Vec<&str> = row.splitn(12, '\t').collect();
        let [
            level,
            _,
            block,
            paragraph,
            line,
            _,
            _,
            _,
            _,
            _,
            confidence,
            word,
        ] = cells[..]
        else {
            continue;
        };
        let word = word.trim();
        let Ok(confidence) = confidence.parse::<f32>() else {
            continue;
        };
        if level != "5" || word.is_empty() {
            continue;
        }
        let here = (block, paragraph, line);
        match place {
            Some(before) if before == here => text.push(' '),
            Some((b, p, _)) if (b, p) != (block, paragraph) => text.push_str("\n\n"),
            Some(_) => text.push('\n'),
            None => {}
        }
        place = Some(here);
        text.push_str(word);
        let weight = word.chars().count() as f32;
        sum += confidence.clamp(0.0, 100.0) * weight;
        letters += weight;
    }
    (text, if letters > 0.0 { sum / letters } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_lines_with_an_average_confidence() {
        let table = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
            1\t1\t0\t0\t0\t0\t0\t0\t100\t100\t-1\t\n\
            5\t1\t1\t1\t1\t1\t0\t0\t10\t10\t90.0\tab\n\
            5\t1\t1\t1\t1\t2\t0\t0\t10\t10\t60.0\tc\n\
            5\t1\t1\t1\t2\t1\t0\t0\t10\t10\t80.0\td\n\
            5\t1\t2\t1\t1\t1\t0\t0\t10\t10\t95\t \n\
            5\t1\t3\t1\t1\t1\t0\t0\t10\t10\t80.0\te\n\
            broken row";
        assert_eq!(words(table), ("ab c\nd\n\ne".to_owned(), 80.0));
        assert_eq!(words(""), (String::new(), 0.0));
    }
}
