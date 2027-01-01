//! Fetches one model file over HTTPS into a file that the caller names, and goes on where an earlier
//! try stopped, and asks for the newest version of Nearfold ([`release`]). This is the only code of Nearfold that opens a connection to another computer.
//!
//! Only the addresses in [`source`] are asked, and redirects are followed only within their sites.
//! The request carries nothing about this PC or its files: no account, no cookie, no identifier.
//! Nothing here says whether the bytes are right. The caller checks the SHA-256 before using them.

pub mod release;

use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::http::{Response, StatusCode, header};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Sent in place of anything that names the person, the PC or its version of Nearfold.
const AGENT: &str = "model-download";
const CHUNK: usize = 1 << 18;
const MAX_REDIRECTS: usize = 5;
/// How often it is asked whether the person cancelled.
const TICK: Duration = Duration::from_millis(200);
/// A server that sends nothing for this long is given up.
const SILENT: Duration = Duration::from_secs(60);

/// Where a model file is published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    /// The site, as the person is told it.
    pub site: &'static str,
    url: &'static str,
}

/// The publisher's own repository on Hugging Face, at one fixed version of it, so that the address
/// keeps giving the same file.
macro_rules! hugging_face {
    ($repository:literal, $version:literal, $file:literal) => {
        Some(Source {
            site: "Hugging Face",
            url: concat!(
                "https://huggingface.co/",
                $repository,
                "/resolve/",
                $version,
                "/",
                $file
            ),
        })
    };
}

/// The address of the file with this SHA-256, or `None` if Nearfold knows of none.
pub fn source(sha256: &str) -> Option<Source> {
    match sha256 {
        "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889" => hugging_face!(
            "unsloth/gemma-4-E2B-it-qat-GGUF",
            "66a399f68ddd113b06dff02fca9523e55465d11d",
            "gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf"
        ),
        "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4" => hugging_face!(
            "unsloth/Qwen3.5-4B-GGUF",
            "e87f176479d0855a907a41277aca2f8ee7a09523",
            "Qwen3.5-4B-Q4_K_M.gguf"
        ),
        "06e7a7e594a26985523c18383aba4aad39fe6e14f08ffc6ab5b554e1ccdc3cff" => hugging_face!(
            "nomic-ai/nomic-embed-text-v2-moe-GGUF",
            "ffbcf4c99e5d617dda10ec8c0e9f75754b0cbb80",
            "nomic-embed-text-v2-moe.Q8_0.gguf"
        ),
        "a5db3381f2e514d3490a3a31fe70eb1a65e95016c85c6c2c23223b810806594f" => hugging_face!(
            "nomic-ai/nomic-embed-text-v2-moe-GGUF",
            "ffbcf4c99e5d617dda10ec8c0e9f75754b0cbb80",
            "nomic-embed-text-v2-moe.f16.gguf"
        ),
        "ef6b936f4c9b1d90a3b68634b60c4ed8576b26172b33c2535ec0e933c9edb823" => hugging_face!(
            "csukuangfj/sherpa-onnx-whisper-base.en",
            "59eea950fc76df2453efb57e6c0fd334548e8ffe",
            "base.en-encoder.int8.onnx"
        ),
        "f7162ad6db2dbef16cfaeaa7f945b9d7dd9c1b8d472f6aca82f2273d185e4d41" => hugging_face!(
            "csukuangfj/sherpa-onnx-whisper-base.en",
            "59eea950fc76df2453efb57e6c0fd334548e8ffe",
            "base.en-decoder.int8.onnx"
        ),
        "306cd27f03c1a714eca7108e03d66b7dc042abe8c258b44c199a7ed9838dd930" => hugging_face!(
            "csukuangfj/sherpa-onnx-whisper-base.en",
            "59eea950fc76df2453efb57e6c0fd334548e8ffe",
            "base.en-tokens.txt"
        ),
        "915c71e04dd7e5378a4057fdebb252b3a587188e4e99db6d7ce0909ad5ad05fa" => hugging_face!(
            "NiranjanYadavIN/indicconformer-sherpa-onnx",
            "dc0fe4b4f11c4970a76b2935a4191d7da3d128cc",
            "hi/model.int8.onnx"
        ),
        "ee60967630213f31951817ac8b402b92ec18cce80718a24a49b388e56672dfb2" => hugging_face!(
            "NiranjanYadavIN/indicconformer-sherpa-onnx",
            "dc0fe4b4f11c4970a76b2935a4191d7da3d128cc",
            "tokens.txt"
        ),
        "b40f62b166ac8164b0627ef48a0b358eda0985e272fb03ef5252e7206305da11" => hugging_face!(
            "csukuangfj/kokoro-multi-lang-v1_0",
            "8da34122463e59320677a45b8b86ff182ba07c82",
            "model.onnx"
        ),
        "1c5a5b983d3d50d8586d437a51f3faa2da7919ce76a013c081e65671a3447c29" => hugging_face!(
            "csukuangfj/kokoro-multi-lang-v1_0",
            "8da34122463e59320677a45b8b86ff182ba07c82",
            "voices.bin"
        ),
        "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14" => hugging_face!(
            "csukuangfj/kokoro-multi-lang-v1_0",
            "8da34122463e59320677a45b8b86ff182ba07c82",
            "lexicon-us-en.txt"
        ),
        "6ebb6bb288f20f3ae8d004d3c2ca27697da27c037d75e81a60e2a6a663f95425" => hugging_face!(
            "csukuangfj/kokoro-multi-lang-v1_0",
            "8da34122463e59320677a45b8b86ff182ba07c82",
            "tokens.txt"
        ),
        "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "duration_predictor.int8.onnx"
        ),
        "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "text_encoder.int8.onnx"
        ),
        "20cd86fa5c6effedfda0e7cffe5b0569ca401c440a0c3a1d72bf39286c0db3fd" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "vector_estimator.int8.onnx"
        ),
        "e923d60f53f95eb1ce235f1dc33ec56d9c057823c96fa6f8acf98f32b0da6152" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "vocoder.int8.onnx"
        ),
        "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "tts.json"
        ),
        "8402ca48e5189a8950138580b0fff64db6f072f24ac07cd54ba8b2fbb9883b30" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "unicode_indexer.bin"
        ),
        "67d5209b0ee8ce6c74105ffbe12fe6a7628aea3b4ba2fcb308a4a67938a93ce8" => hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "voice.bin"
        ),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    /// No connection, or it broke. What arrived is kept.
    Offline,
    /// The server answered, but not with the file.
    Refused,
    /// The part on this PC could not be written, for example because the disk is full.
    Disk,
}

/// Which addresses may be asked. The tests use a server on this computer instead.
type Allow = fn(&str) -> bool;

/// HTTPS to Hugging Face and to the hosts it keeps files on.
fn published(url: &str) -> bool {
    let Ok(url) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let host = url.host().unwrap_or_default();
    url.scheme_str() == Some("https")
        && url.port_u16().is_none_or(|port| port == 443)
        && (host == "huggingface.co" || host.ends_with(".hf.co"))
}

/// Makes `part` the file of `size` bytes, adding to what is already in it. `progress` is told how
/// many bytes are there.
pub fn fetch(
    source: &Source,
    part: &Path,
    size: u64,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Error> {
    fetch_from(source, published, part, size, cancelled, progress)
}

fn fetch_from(
    source: &Source,
    allow: Allow,
    part: &Path,
    size: u64,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), Error> {
    let mut have = match std::fs::symlink_metadata(part) {
        Ok(found) if found.is_file() && found.len() <= size => found.len(),
        Ok(_) => {
            std::fs::remove_file(part).map_err(|_| Error::Disk)?;
            0
        }
        Err(_) => 0,
    };
    progress(have);
    if have == size {
        return Ok(());
    }

    let agent = agent();
    let response = get(&agent, allow, source.url, have)?;
    match response.status() {
        StatusCode::PARTIAL_CONTENT if have > 0 => {
            let range = response.headers().get(header::CONTENT_RANGE);
            let from = format!("bytes {have}-");
            if !range.is_some_and(|range| range.as_bytes().starts_with(from.as_bytes())) {
                return Err(Error::Refused);
            }
        }
        // The server sends the whole file, so what is there is replaced.
        StatusCode::OK => have = 0,
        _ => return Err(Error::Refused),
    }

    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .append(have > 0)
        .truncate(have == 0)
        .open(part)
        .map_err(|_| Error::Disk)?;
    // Read on a thread of its own, so that cancelling works while the server is silent. It ends
    // with the next piece after this function has returned.
    let (send, pieces) = mpsc::sync_channel::<io::Result<Vec<u8>>>(4);
    let mut body = response.into_body().into_reader();
    thread::spawn(move || {
        loop {
            let mut piece = vec![0; CHUNK];
            let read = body.read(&mut piece).map(|length| {
                piece.truncate(length);
                piece
            });
            let last = read.as_ref().map_or(true, Vec::is_empty);
            if send.send(read).is_err() || last {
                break;
            }
        }
    });
    let mut heard = Instant::now();
    loop {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        match pieces.recv_timeout(TICK) {
            Ok(Ok(piece)) if piece.is_empty() => break,
            Ok(Ok(piece)) => {
                heard = Instant::now();
                have += piece.len() as u64;
                if have > size {
                    return Err(Error::Refused);
                }
                file.write_all(&piece).map_err(|_| Error::Disk)?;
                progress(have);
            }
            Err(RecvTimeoutError::Timeout) if heard.elapsed() < SILENT => {}
            _ => return Err(Error::Offline),
        }
    }
    file.sync_all().map_err(|_| Error::Disk)?;
    if have == size {
        Ok(())
    } else {
        Err(Error::Offline)
    }
}

fn agent() -> Agent {
    Agent::config_builder()
        // The certificates and the TLS of the system.
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent(AGENT)
        .http_status_as_error(false)
        // Followed here, one at a time, so that each address can be checked first.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(SILENT))
        .build()
        .into()
}

/// Asks for `url` from byte `from` on.
fn get(agent: &Agent, allow: Allow, url: &str, from: u64) -> Result<Response<ureq::Body>, Error> {
    let mut url = url.to_owned();
    for _ in 0..=MAX_REDIRECTS {
        if !allow(&url) {
            return Err(Error::Refused);
        }
        let mut request = agent.get(&url);
        if from > 0 {
            request = request.header(header::RANGE, format!("bytes={from}-"));
        }
        let response = request.call().map_err(|_| Error::Offline)?;
        if !response.status().is_redirection() {
            return Ok(response);
        }
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|location| location.to_str().ok())
            .ok_or(Error::Refused)?;
        url = absolute(&url, location);
    }
    Err(Error::Refused)
}

/// Hugging Face also sends redirects that are only a path on the same host.
fn absolute(from: &str, location: &str) -> String {
    let parts = from.parse::<ureq::http::Uri>().ok();
    let same_host = location.starts_with('/') && !location.starts_with("//");
    match parts
        .as_ref()
        .and_then(|url| url.scheme_str().zip(url.authority()))
    {
        Some((scheme, host)) if same_host => format!("{scheme}://{host}{location}"),
        _ => location.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const FILE: &[u8] = b"a stand-in for a model file";

    fn here(url: &str) -> bool {
        url.starts_with("http://127.0.0.1:")
    }

    /// Answers one request for each reply, and keeps the headers it was sent.
    pub(crate) fn server(replies: Vec<Vec<u8>>) -> (Source, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("an address");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&asked);
        thread::spawn(move || {
            for reply in replies {
                let (mut stream, _) = listener.accept().expect("a request");
                let mut lines = BufReader::new(&stream).lines();
                let mut head = String::new();
                while let Some(Ok(line)) = lines.next() {
                    if line.is_empty() {
                        break;
                    }
                    head.push_str(&line.to_lowercase());
                    head.push('\n');
                }
                kept.lock().expect("the list").push(head);
                let _ = stream.write_all(&reply);
            }
        });
        let url = Box::leak(format!("http://{address}/file").into_boxed_str());
        let source = Source {
            site: "a test",
            url,
        };
        (source, asked)
    }

    pub(crate) fn reply(status: &str, extra: &str, length: usize, body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{extra}\r\n"
        );
        [head.as_bytes(), body].concat()
    }

    fn run(source: &Source, part: &Path) -> Result<(), Error> {
        let size = FILE.len() as u64;
        fetch_from(source, here, part, size, &|| false, &mut |_| {})
    }

    #[test]
    fn a_cut_download_goes_on_where_it_stopped() {
        let folder = tempfile::tempdir().expect("a folder");
        let part = folder.path().join("part");
        let size = FILE.len();
        let rest = format!("Content-Range: bytes 10-{}/{size}\r\n", size - 1);
        let (source, asked) = server(vec![
            reply("200 OK", "", size, &FILE[..10]),
            reply("206 Partial Content", &rest, size - 10, &FILE[10..]),
        ]);
        assert_eq!(run(&source, &part), Err(Error::Offline));
        assert_eq!(std::fs::read(&part).expect("the part"), &FILE[..10]);
        run(&source, &part).expect("the rest");
        assert_eq!(std::fs::read(&part).expect("the file"), FILE);
        let asked = asked.lock().expect("the list");
        assert!(asked[1].contains("range: bytes=10-"));
        assert!(asked[0].contains("user-agent: model-download"));
        // A complete file is not asked for again.
        run(&source, &part).expect("nothing to do");
    }

    #[test]
    fn a_whole_file_in_place_of_the_rest_replaces_the_part() {
        let folder = tempfile::tempdir().expect("a folder");
        let part = folder.path().join("part");
        std::fs::write(&part, b"old").expect("a part");
        let (source, _) = server(vec![reply("200 OK", "", FILE.len(), FILE)]);
        run(&source, &part).expect("the file");
        assert_eq!(std::fs::read(&part).expect("the file"), FILE);
    }

    #[test]
    fn errors_too_much_data_and_other_addresses_are_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let part = folder.path().join("part");
        let long = [FILE, FILE].concat();
        let away = "Location: http://example.invalid/file\r\n";
        for bad in [
            reply("404 Not Found", "", 0, b""),
            reply("200 OK", "", long.len(), &long),
            reply("307 Temporary Redirect", away, 0, b""),
        ] {
            let (source, _) = server(vec![bad]);
            assert_eq!(run(&source, &part), Err(Error::Refused));
            let _ = std::fs::remove_file(&part);
        }
    }

    #[test]
    fn cancelling_keeps_what_arrived() {
        let folder = tempfile::tempdir().expect("a folder");
        let part = folder.path().join("part");
        std::fs::write(&part, &FILE[..4]).expect("a part");
        let (source, _) = server(vec![reply(
            "206 Partial Content",
            "Content-Range: bytes 4-26/27\r\n",
            23,
            b"",
        )]);
        let size = FILE.len() as u64;
        let result = fetch_from(&source, here, &part, size, &|| true, &mut |_| {});
        assert_eq!(result, Err(Error::Cancelled));
        assert_eq!(std::fs::read(&part).expect("the part"), &FILE[..4]);
    }

    #[test]
    fn a_redirect_that_is_only_a_path_stays_on_the_host() {
        let folder = tempfile::tempdir().expect("a folder");
        let part = folder.path().join("part");
        let (source, asked) = server(vec![
            reply("307 Temporary Redirect", "Location: /moved\r\n", 0, b""),
            reply("200 OK", "", FILE.len(), FILE),
        ]);
        run(&source, &part).expect("the file");
        assert!(asked.lock().expect("the list")[1].starts_with("get /moved "));
    }

    #[test]
    fn only_the_publisher_is_asked_over_https() {
        assert!(published("https://huggingface.co/x"));
        assert!(published("https://us.aws.cdn.hf.co/x?sig=1"));
        assert!(!published("http://huggingface.co/x"));
        assert!(!published("https://huggingface.co.example.org/x"));
        assert!(!published("https://example-hf.co/x"));
        assert!(!published("https://huggingface.co:8443/x"));
    }
}
