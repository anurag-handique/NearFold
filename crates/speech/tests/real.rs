//! The real sherpa-onnx, models and recordings. Set these, as docs/HANDOVER.md says; without them the tests that
//! need them are skipped:
//! - `NEOFILE_SPEECH`: the folder that `scripts/speech.mjs` fills with the libraries and the speech finder.
//! - `NEOFILE_SPEECH_MODELS`: a folder with one folder for each model of the list.
//! - `NEOFILE_VOICES`: the same for the list of voices.
//! - `NEOFILE_SPEECH_SOUNDS`: a folder with `en.wav` and `hi.wav`, 16 bits and one channel, and what is said
//!   in them in `en.txt` and `hi.txt`.

use neofile_speech::{
    Failure, LONGEST_SECONDS, Limits, Listener, MODELS, Programs, Talker, VOICES,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

static GO: AtomicBool = AtomicBool::new(false);

fn folder(name: &str) -> Option<PathBuf> {
    let found = std::env::var_os(name).map(PathBuf::from);
    if found.is_none() {
        println!("skipped: {name} is not set");
    }
    found
}

fn host() -> PathBuf {
    env!("CARGO_BIN_EXE_neofile-speech-host").into()
}

fn listener(language: &str, libraries: PathBuf, models: &Path) -> Listener {
    let model = MODELS.iter().find(|m| m.language == language).unwrap();
    let programs = Programs {
        host: host(),
        libraries,
    };
    Listener::new(programs, model, models.join(model.id), Limits::default())
}

fn sound(path: &Path) -> (u32, Vec<i16>) {
    let bytes = fs::read(path).unwrap();
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let (pairs, _) = bytes[44..].as_chunks();
    (
        rate,
        pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect(),
    )
}

fn words(text: &str) -> Vec<String> {
    let plain: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_ascii_punctuation() && *c != '।')
        .collect();
    plain.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn speech_becomes_text_in_both_languages() {
    let (Some(libraries), Some(models), Some(sounds)) = (
        folder("NEOFILE_SPEECH"),
        folder("NEOFILE_SPEECH_MODELS"),
        folder("NEOFILE_SPEECH_SOUNDS"),
    ) else {
        return;
    };
    for language in ["en", "hi"] {
        let mut listener = listener(language, libraries.clone(), &models);
        let begin = Instant::now();
        listener.start(&GO).unwrap();
        let opened = begin.elapsed();
        let (rate, samples) = sound(&sounds.join(format!("{language}.wav")));
        let begin = Instant::now();
        let heard = listener.hear(rate, &samples, &GO).unwrap();
        println!(
            "{language}: opened in {opened:.1?}, {:.1} s heard in {:.1?}",
            samples.len() as f32 / rate as f32,
            begin.elapsed()
        );
        let text: Vec<&str> = heard.iter().map(|part| part.text.as_str()).collect();
        let (text, said) = (
            words(&text.join(" ")),
            words(&fs::read_to_string(sounds.join(format!("{language}.txt"))).unwrap()),
        );
        let right = said.iter().filter(|word| text.contains(word)).count();
        assert!(right * 10 >= said.len() * 8, "{right} of {}", said.len());
        let end = heard.last().unwrap().end_ms;
        assert!(end <= samples.len() as u64 * 1000 / u64::from(rate) + 100);

        // A microphone with another rate.
        let tripled: Vec<i16> = samples.iter().flat_map(|&one| [one; 3]).collect();
        assert!(!listener.hear(rate * 3, &tripled, &GO).unwrap().is_empty());
        // Nobody speaks, or there is no sound at all.
        assert_eq!(
            listener.hear(rate, &vec![0; rate as usize * 5], &GO),
            Ok(vec![])
        );
        assert_eq!(listener.hear(rate, &[], &GO), Ok(vec![]));
        let noise: Vec<i16> = (0_u32..80_000)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 20) as i16 / 8)
            .collect();
        assert!(listener.hear(rate, &noise, &GO).is_ok());
        // Too long, and stopped. The next one works again.
        let long = vec![0; (LONGEST_SECONDS + 1) * rate as usize];
        assert_eq!(listener.hear(rate, &long, &GO), Err(Failure::TooLong));
        let stop = AtomicBool::new(true);
        assert_eq!(
            listener.hear(rate, &samples, &stop),
            Err(Failure::Cancelled)
        );
        assert_eq!(listener.hear(rate, &samples, &GO).unwrap(), heard);
    }
}

#[test]
fn a_changed_model_or_library_is_refused() {
    let (Some(libraries), Some(models)) =
        (folder("NEOFILE_SPEECH"), folder("NEOFILE_SPEECH_MODELS"))
    else {
        return;
    };
    let copy = tempfile::tempdir().unwrap();
    let model = MODELS.iter().find(|m| m.language == "hi").unwrap();
    let to = copy.path().join(model.id);
    fs::create_dir(&to).unwrap();
    for file in model.files {
        fs::copy(models.join(model.id).join(file.name), to.join(file.name)).unwrap();
    }
    let start = |libraries: &Path| listener("hi", libraries.to_owned(), copy.path()).start(&GO);
    assert_eq!(start(&libraries), Ok(()));
    let mut tokens = fs::read(to.join("tokens.txt")).unwrap();
    tokens[0] ^= 1;
    fs::write(to.join("tokens.txt"), tokens).unwrap();
    assert_eq!(start(&libraries), Err(Failure::NotTrusted));
}

/// Without any of the real files.
#[test]
fn nothing_starts_without_the_libraries_or_the_model() {
    let empty = tempfile::tempdir().unwrap();
    let start = |libraries: &Path| {
        listener("en", libraries.to_owned(), empty.path())
            .start(&GO)
            .unwrap_err()
    };
    assert_eq!(start(empty.path()), Failure::NotAvailable);
    assert_eq!(start(Path::new("speech")), Failure::NotAvailable);
    fs::write(empty.path().join(neofile_speech::SPEECH_FINDER), "x").unwrap();
    assert_eq!(start(empty.path()), Failure::ModelUnreadable);
}

/// The host answers nonsense by ending, and never waits for ever.
#[test]
fn the_host_ends_when_it_is_told_nonsense() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let begin = Instant::now();
    for line in [
        "",
        "nonsense\n",
        "{\"Cancel\":{\"id\":1}}\n",
        "{\"Setup\":{\"libraries\":\"/none\",\"model\":\"/none\",\"kind\":\"Whisper\",\"files\":[],\"threads\":1,\"memory_bytes\":1}}\n",
    ] {
        let mut child = Command::new(host())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(line.as_bytes());
        let output = child.wait_with_output().unwrap();
        assert!(!String::from_utf8_lossy(&output.stdout).contains("Ready\"\n"));
    }
    assert!(begin.elapsed() < Duration::from_secs(20));
}

/// The recording comes through the pipe, in the format it has.
#[test]
fn a_recording_becomes_text_with_times() {
    let (Some(libraries), Some(models), Some(sounds)) = (
        folder("NEOFILE_SPEECH"),
        folder("NEOFILE_SPEECH_MODELS"),
        folder("NEOFILE_SPEECH_SOUNDS"),
    ) else {
        return;
    };
    let mut listener = listener("en", libraries, &models);
    // The same words three times, so that the times can be told apart.
    let once = fs::read(sounds.join("en.wav")).unwrap();
    let mut bytes = once.clone();
    bytes.extend_from_slice(&once[44..]);
    bytes.extend_from_slice(&once[44..]);
    let data = (bytes.len() - 44) as u32;
    bytes[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    bytes[40..44].copy_from_slice(&data.to_le_bytes());
    let seconds = f64::from(data) / 32_000.0;
    let size = bytes.len() as u64;
    let mut told = Vec::new();
    let begin = Instant::now();
    let found = listener
        .transcribe(
            &mut std::io::Cursor::new(&bytes),
            size,
            &GO,
            &mut |done, total| {
                told.push((done, total));
            },
        )
        .unwrap()
        .unwrap();
    println!("{seconds:.0} s in {:.1?}", begin.elapsed());
    assert!(found.complete);
    let text: Vec<&str> = found.heard.iter().map(|part| part.text.as_str()).collect();
    let said = words(&fs::read_to_string(sounds.join("en.txt")).unwrap());
    let last = said.last().unwrap();
    let times = words(&text.join(" "))
        .iter()
        .filter(|word| *word == last)
        .count();
    assert!(times >= 3, "{text:?}");
    let end = found.heard.last().unwrap().end_ms as f64 / 1000.0;
    assert!((seconds * 0.8..seconds + 1.0).contains(&end), "{end}");
    assert!((told.last().unwrap().0.as_secs_f64() - seconds).abs() < 0.5);

    // A file without sound, one that ends too early, and then a good one again with the same program.
    let letter = b"no sound at all".repeat(3000);
    let size_of = letter.len() as u64;
    let none = listener.transcribe(
        &mut std::io::Cursor::new(letter),
        size_of,
        &GO,
        &mut |_, _| {},
    );
    assert_eq!(none, Ok(None));
    let cut = bytes[..bytes.len() / 2].to_vec();
    let cut = listener.transcribe(&mut std::io::Cursor::new(cut), size, &GO, &mut |_, _| {});
    assert!(!cut.unwrap().unwrap().complete);
    let stop = AtomicBool::new(true);
    let stopped = listener.transcribe(
        &mut std::io::Cursor::new(&bytes),
        size,
        &stop,
        &mut |_, _| {},
    );
    assert_eq!(stopped, Err(Failure::Cancelled));
}

/// Both voices, heard by our own models. The numbers and names are those that the voices cannot say by
/// themselves.
#[test]
fn what_is_read_aloud_is_understood() {
    let (Some(libraries), Some(models), Some(voices)) = (
        folder("NEOFILE_SPEECH"),
        folder("NEOFILE_SPEECH_MODELS"),
        folder("NEOFILE_VOICES"),
    ) else {
        return;
    };
    let texts = [
        (
            "en",
            "I found 3 files. The newest is invoice_2025.pdf, from Anurag, in the Downloads folder. It has 48 pages.",
            &[
                "found",
                "files",
                "invoice",
                "2025",
                "pdf",
                "downloads",
                "folder",
                "48",
                "pages",
            ][..],
        ),
        (
            "hi",
            "मुझे 3 फ़ाइलें मिलीं। 2025 की रिपोर्ट में 48 पन्ने हैं। कुल राशि ₹1,250 है।",
            &[
                "मुझे",
                "तीन",
                "हज़ार",
                "पच्चीस",
                "रिपोर्ट",
                "अड़तालीस",
                "राशि",
                "पचास",
                "रुपये",
            ][..],
        ),
    ];
    for (language, text, words) in texts {
        let voice = VOICES.iter().find(|m| m.language == language).unwrap();
        let programs = Programs {
            host: host(),
            libraries: libraries.clone(),
        };
        let mut talker = Talker::new(programs, voice, voices.join(voice.id), Limits::default());
        for turn in 0..2 {
            let begun = Instant::now();
            let (mut samples, mut first) = (Vec::new(), None);
            talker
                .say(text, 16_000, &GO, &mut |part| {
                    first.get_or_insert_with(|| begun.elapsed());
                    samples.extend(part);
                })
                .unwrap();
            let length = Duration::from_secs_f64(samples.len() as f64 / 16_000.0);
            println!(
                "{} {turn}: {length:.1?} of sound in {:.1?}, the first after {:.1?}",
                voice.name,
                begun.elapsed(),
                first.unwrap()
            );
            let heard = listener(language, libraries.clone(), &models)
                .hear(16_000, &samples, &GO)
                .unwrap();
            let heard: Vec<String> = heard.into_iter().map(|part| part.text).collect();
            let heard = heard.join(" ").to_lowercase();
            println!("{heard}");
            let simple = |text: &str| text.replace('\u{93c}', "");
            let missed: Vec<_> = words
                .iter()
                .filter(|word| !simple(&heard).contains(&simple(word)))
                .collect();
            assert!(missed.len() <= 2, "{missed:?}");
        }
        // Nothing to say is not a mistake.
        talker
            .say(" . ", 48_000, &GO, &mut |_| panic!("no sound"))
            .unwrap();
        // Cancelled at the first sound, and used again.
        let stop = AtomicBool::new(false);
        let stopped = talker.say(text, 48_000, &stop, &mut |_| {
            stop.store(true, std::sync::atomic::Ordering::Relaxed)
        });
        assert_eq!(stopped, Err(Failure::Cancelled));
        talker.say("2", 48_000, &GO, &mut |_| {}).unwrap();
    }
}

/// From a voice to the right file: requests are spoken, heard, cleaned up and compared with names.
#[test]
fn a_spoken_request_finds_the_file() {
    let (Some(libraries), Some(models), Some(voices)) = (
        folder("NEOFILE_SPEECH"),
        folder("NEOFILE_SPEECH_MODELS"),
        folder("NEOFILE_VOICES"),
    ) else {
        return;
    };
    let voice = VOICES.iter().find(|m| m.language == "en").unwrap();
    let programs = Programs {
        host: host(),
        libraries: libraries.clone(),
    };
    let mut talker = Talker::new(programs, voice, voices.join(voice.id), Limits::default());
    let mut ears = listener("en", libraries, &models);
    let names = [
        "06tables.md",
        "Boiler receipt 2026.pdf",
        "HousePlan-final.docx",
        "Invoice-0412-Harbour-Print.pdf",
        "Insurance policy.pdf",
        "holiday_photos.zip",
        "salary_march.xlsx",
        "README.md",
    ];
    let mut wrong = Vec::new();
    for (said, meant) in [
        ("zero six tables dot M D", 0),
        ("oh six tables", 0),
        ("boiler receipt twenty twenty six", 1),
        ("house plan final", 2),
        ("invoice harbour print", 3),
        ("insurance policy dot P D F", 4),
        ("holiday photos", 5),
        ("salary march", 6),
        ("read me dot M D", 7),
    ] {
        let mut samples = Vec::new();
        talker
            .say(&format!("Find {said}."), 16_000, &GO, &mut |part| {
                samples.extend(part);
            })
            .unwrap();
        let begun = Instant::now();
        let heard: Vec<String> = ears
            .hear(16_000, &samples, &GO)
            .unwrap()
            .into_iter()
            .map(|part| part.text)
            .collect();
        let took = begun.elapsed();
        let heard = heard.join(" ");
        let text = neofile_name_match::typed(&neofile_name_match::file_words(&heard));
        let (_, name) = text.split_once(' ').unwrap_or(("", &text));
        let wanted = neofile_name_match::Wanted::new(name);
        let best = names
            .iter()
            .filter_map(|name| Some((wanted.as_ref()?.score(name)?, *name)))
            .max();
        println!("{said} | {heard} | {text} | {best:?} | {took:.1?}");
        if best.is_none_or(|(_, name)| name != names[meant]) {
            wrong.push(said);
        }
    }
    assert!(wrong.len() <= 1, "{wrong:?}");
}
