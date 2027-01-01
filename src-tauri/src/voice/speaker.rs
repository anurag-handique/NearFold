//! Reads text aloud with the voices that are on this PC already. Nothing is downloaded, and the text goes to no
//! other place: only voices that the system keeps on the PC are used.

/// Reading out more than this takes minutes. The rest is left on the screen.
const MOST_BYTES: usize = 3000;

/// What is read of this text.
fn part(text: &str) -> String {
    let mut end = text.len().min(MOST_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end]
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Hindi letters need a voice that knows them.
fn is_hindi(text: &str) -> bool {
    let hindi = |c: &char| ('\u{900}'..='\u{97f}').contains(c);
    text.chars().filter(hindi).count() * 2 > text.chars().filter(|c| c.is_alphabetic()).count()
}

#[cfg(windows)]
pub use windows_voice::Speaker;

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_voice {
    use super::{is_hindi, part};
    use std::sync::mpsc::{Sender, channel};
    use std::thread;
    use windows::Win32::Media::Speech::{
        ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SPCAT_VOICES, SPF_ASYNC, SPF_IS_NOT_XML,
        SPF_PURGEBEFORESPEAK, SpObjectTokenCategory, SpVoice,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::core::{HSTRING, w};

    /// A thread of its own keeps the voice. `None` tells it to be quiet.
    pub struct Speaker(Sender<Option<String>>);

    impl Speaker {
        pub fn new() -> Self {
            let (say, texts) = channel::<Option<String>>();
            thread::spawn(move || {
                // SAFETY: each thread that uses COM says so first, and takes it back at its end.
                if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                    return;
                }
                let mut voice: Option<ISpVoice> = None;
                for text in texts {
                    match text {
                        Some(text) => {
                            // Made when it is first needed, which takes a moment.
                            if voice.is_none() {
                                // SAFETY: COM is ready on this thread.
                                voice =
                                    unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }.ok();
                            }
                            if let Some(voice) = &voice {
                                speak(voice, &text);
                            }
                        }
                        None => {
                            if let Some(voice) = &voice {
                                be_quiet(voice);
                            }
                        }
                    }
                }
                drop(voice);
                // SAFETY: the voice, the last thing of COM here, is gone.
                unsafe { CoUninitialize() };
            });
            Self(say)
        }

        pub fn say(&self, text: &str) {
            let _ = self.0.send(Some(part(text)));
        }

        pub fn stop(&self) {
            let _ = self.0.send(None);
        }
    }

    fn speak(voice: &ISpVoice, text: &str) {
        let token = if is_hindi(text) { hindi() } else { None };
        let flags = (SPF_ASYNC.0 | SPF_IS_NOT_XML.0 | SPF_PURGEBEFORESPEAK.0) as u32;
        // SAFETY: the text lives until the call returns, which copies it. Without a Hindi voice, the usual one
        // says what it can.
        unsafe {
            let _ = voice.SetVoice(token.as_ref());
            let _ = voice.Speak(&HSTRING::from(text), flags, None);
        }
    }

    fn be_quiet(voice: &ISpVoice) {
        // SAFETY: an empty text that only stops the one before it.
        unsafe {
            let _ = voice.Speak(w!(""), (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32, None);
        }
    }

    fn hindi() -> Option<ISpObjectToken> {
        // SAFETY: COM is ready on this thread, and everything here is counted by it.
        unsafe {
            let category: ISpObjectTokenCategory =
                CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL).ok()?;
            category.SetId(SPCAT_VOICES, false).ok()?;
            // 439 is Hindi, as Windows numbers languages.
            category
                .EnumTokens(w!("Language=439"), w!(""))
                .ok()?
                .Item(0)
                .ok()
        }
    }
}

#[cfg(not(windows))]
pub use system_program::Speaker;

#[cfg(not(windows))]
mod system_program {
    use super::{is_hindi, part};
    use std::io::Write;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, PoisonError};

    /// eSpeak NG, if the system has it. It is under the GPL, so it is a program of its own and not shipped.
    const PROGRAMS: [&str; 2] = ["/usr/bin/espeak-ng", "/usr/bin/espeak"];

    pub struct Speaker(Mutex<Option<Child>>);

    impl Speaker {
        pub fn new() -> Self {
            Self(Mutex::new(None))
        }

        pub fn say(&self, text: &str) {
            self.stop();
            let Some(program) = PROGRAMS.iter().find(|path| Path::new(path).is_file()) else {
                return;
            };
            let child = Command::new(program)
                .args(["-v", if is_hindi(text) { "hi" } else { "en" }, "--stdin"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut child) = child {
                // Not an argument, because other users can see those. It is shorter than a pipe holds.
                if let Some(mut input) = child.stdin.take() {
                    let _ = input.write_all(part(text).as_bytes());
                }
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
            }
        }

        pub fn stop(&self) {
            let child = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(mut child) = child {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    impl Drop for Speaker {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_between_letters() {
        let long = "क".repeat(2000);
        let read = part(&long);
        assert_eq!(read.len(), MOST_BYTES);
        assert_eq!(part("a\u{0}b\nc"), "a b c");
        assert!(is_hindi("किराया 18,500 है"));
        assert!(!is_hindi("The rent (किराया) is 18,500."));
        assert!(!is_hindi(""));
    }

    #[test]
    fn it_can_be_told_to_stop_at_any_time() {
        let speaker = Speaker::new();
        speaker.stop();
        speaker.stop();
    }
}
