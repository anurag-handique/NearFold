//! Fetches one model file over HTTPS into a file that the caller names, and goes on where an earlier
//! try stopped. This is the only code of Nearfold that opens a connection to another computer.
//!
//! Only the addresses in [`source`] are asked, and redirects are followed only within their sites.
//! The request carries nothing about this PC or its files: no account, no cookie, no identifier.
//! Nothing here says whether the bytes are right. The caller checks the SHA-256 before using them.

use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::config::RedirectAuthHeaders;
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
    /// Docker Hub gives a short-lived pass to anyone, without an account.
    pass: Option<&'static str>,
}

macro_rules! docker {
    ($repository:literal, $sha256:literal) => {
        Some(Source {
            site: "Docker Hub",
            url: concat!(
                "https://registry-1.docker.io/v2/",
                $repository,
                "/blobs/sha256:",
                $sha256
            ),
            pass: Some(concat!(
                "https://auth.docker.io/token?service=registry.docker.io&scope=repository:",
                $repository,
                ":pull"
            )),
        })
    };
}

/// The address of the file with this SHA-256, or `None` if Nearfold knows of none.
///
/// Docker Hub names a file by its SHA-256, so these addresses cannot give another file.
pub fn source(sha256: &str) -> Option<Source> {
    match sha256 {
        "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889" => docker!(
            "ai/gemma4",
            "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889"
        ),
        "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4" => docker!(
            "ai/qwen3.5",
            "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4"
        ),
        "a5db3381f2e514d3490a3a31fe70eb1a65e95016c85c6c2c23223b810806594f" => docker!(
            "ai/nomic-embed-text-v2-moe",
            "a5db3381f2e514d3490a3a31fe70eb1a65e95016c85c6c2c23223b810806594f"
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

/// HTTPS to the sites of the sources and to the hosts they keep their files on.
fn published(url: &str) -> bool {
    let Ok(url) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let host = url.host().unwrap_or_default();
    url.scheme_str() == Some("https")
        && url.port_u16().is_none_or(|port| port == 443)
        && [".docker.io", ".docker.com"]
            .iter()
            .any(|site| host.ends_with(site))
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
    let pass = match source.pass {
        Some(url) => Some(pass(&agent, allow, url)?),
        None => None,
    };
    let response = get(&agent, allow, source.url, pass.as_deref(), have)?;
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
        .redirect_auth_headers(RedirectAuthHeaders::Never)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(SILENT))
        .build()
        .into()
}

/// Asks for `url` from byte `from` on. The pass goes only to the first address, never to where it
/// redirects.
fn get(
    agent: &Agent,
    allow: Allow,
    url: &str,
    pass: Option<&str>,
    from: u64,
) -> Result<Response<ureq::Body>, Error> {
    let mut url = url.to_owned();
    for hop in 0..=MAX_REDIRECTS {
        if !allow(&url) {
            return Err(Error::Refused);
        }
        let mut request = agent.get(&url);
        if let Some(pass) = pass.filter(|_| hop == 0) {
            request = request.header(header::AUTHORIZATION, format!("Bearer {pass}"));
        }
        if from > 0 {
            request = request.header(header::RANGE, format!("bytes={from}-"));
        }
        let response = request.call().map_err(|_| Error::Offline)?;
        if !response.status().is_redirection() {
            return Ok(response);
        }
        // Only full addresses, which is what these sites send.
        url = response
            .headers()
            .get(header::LOCATION)
            .and_then(|location| location.to_str().ok())
            .ok_or(Error::Refused)?
            .to_owned();
    }
    Err(Error::Refused)
}

fn pass(agent: &Agent, allow: Allow, url: &str) -> Result<String, Error> {
    let mut response = get(agent, allow, url, None, 0)?;
    if response.status() != StatusCode::OK {
        return Err(Error::Refused);
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(1 << 16)
        .read_to_string()
        .map_err(|_| Error::Offline)?;
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|answer| answer.get("token")?.as_str().map(str::to_owned))
        .ok_or(Error::Refused)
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
    fn server(replies: Vec<Vec<u8>>) -> (Source, Arc<Mutex<Vec<String>>>) {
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
            pass: None,
        };
        (source, asked)
    }

    fn reply(status: &str, extra: &str, length: usize, body: &[u8]) -> Vec<u8> {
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
    fn only_the_publishers_are_asked_over_https() {
        assert!(published("https://registry-1.docker.io/v2/x"));
        assert!(published(
            "https://production.cloudfront.docker.com/x?sig=1"
        ));
        assert!(!published("http://registry-1.docker.io/v2/x"));
        assert!(!published("https://docker.com.example.org/x"));
        assert!(!published("https://example-docker.com/x"));
        assert!(!published("https://registry-1.docker.io:8443/x"));
        for url in [
            "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889",
            "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
            "a5db3381f2e514d3490a3a31fe70eb1a65e95016c85c6c2c23223b810806594f",
        ]
        .map(|sha256| source(sha256).expect("a source"))
        {
            assert!(published(url.url) && published(url.pass.expect("a pass")));
        }
    }
}
