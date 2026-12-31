//! Plays llama-server. The contents of the "model" say how it starts, and the question what it does.
//! It also plays one that was taken over, and reports what it could reach.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
use std::process::{Command, exit};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[cfg(unix)]
type Socket = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Socket = TcpStream;

pub fn play(name: &str) -> ! {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments == ["--version"] {
        let build = if name.ends_with("old") { 13367 } else { 13368 };
        eprintln!("version: 1.2.0 (build {build}, commit abc)");
        exit(0);
    }
    let value = |name: &str| {
        let at = arguments.iter().position(|argument| argument == name);
        arguments[at.expect("a missing argument") + 1].clone()
    };
    let mode = fs::read_to_string(value("--model")).unwrap();
    match mode.as_str() {
        "crash" => exit(3),
        "slow" => thread::sleep(Duration::from_secs(600)),
        _ => {}
    }
    let key = (mode != "open").then(|| std::env::var("LLAMA_API_KEY").unwrap());
    let state = Arc::new(State {
        key,
        busy: AtomicBool::new(false),
    });
    let host = value("--host");
    #[cfg(unix)]
    let listener = std::os::unix::net::UnixListener::bind(host).unwrap();
    #[cfg(windows)]
    let listener = std::net::TcpListener::bind(format!("{host}:{}", value("--port"))).unwrap();
    for socket in listener.incoming() {
        let (socket, state) = (socket.unwrap(), state.clone());
        thread::spawn(move || state.answer(socket));
    }
    exit(1);
}

struct State {
    key: Option<String>,
    busy: AtomicBool,
}

impl State {
    fn answer(&self, mut socket: Socket) -> Option<()> {
        let mut input = BufReader::new(socket.try_clone().ok()?);
        let (mut path, mut length, mut key) = (String::new(), 0, None);
        for line in input.by_ref().lines() {
            let line = line.ok()?;
            if line.is_empty() {
                break;
            } else if path.is_empty() {
                path = line.split(' ').nth(1)?.to_owned();
            } else if let Some(value) = line.strip_prefix("Content-Length: ") {
                length = value.parse().ok()?;
            } else if let Some(value) = line.strip_prefix("Authorization: Bearer ") {
                key = Some(value.to_owned());
            }
        }
        let mut body = vec![0; length];
        input.read_exact(&mut body).ok()?;
        if path == "/health" {
            return reply(&mut socket, 200, "{}");
        }
        if self.key.is_some() && key != self.key {
            return reply(&mut socket, 401, "{}");
        }
        match path.as_str() {
            "/props" => reply(&mut socket, 200, r#"{"build_info":"b13368-abc"}"#),
            "/slots" => {
                let busy = self.busy.load(Ordering::Relaxed);
                reply(
                    &mut socket,
                    200,
                    &format!(r#"[{{"is_processing":{busy}}}]"#),
                )
            }
            "/v1/chat/completions" => {
                let body: serde_json::Value = serde_json::from_slice(&body).ok()?;
                let question = body["messages"][0]["content"].as_str()?.to_owned();
                self.busy.store(true, Ordering::Relaxed);
                let result = self.act(&mut socket, &question);
                self.busy.store(false, Ordering::Relaxed);
                result
            }
            "/v1/embeddings" => {
                let body: serde_json::Value = serde_json::from_slice(&body).ok()?;
                let texts: Vec<&str> = body["input"]
                    .as_array()?
                    .iter()
                    .filter_map(|text| text.as_str())
                    .collect();
                vectors(&mut socket, &texts)
            }
            _ => reply(&mut socket, 404, "{}"),
        }
    }

    fn act(&self, socket: &mut Socket, question: &str) -> Option<()> {
        let (word, rest) = question.split_once(' ').unwrap_or((question, ""));
        match word {
            "too-long" => {
                let error = r#"{"error":{"type":"exceed_context_size_error","message":"x"}}"#;
                return reply(socket, 400, error);
            }
            "bad" => return reply(socket, 400, r#"{"error":{"type":"invalid_request_error"}}"#),
            "garbage" => return socket.write_all(b"\0\xff\n\n").ok(),
            _ => {}
        }
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
        )
        .ok()?;
        event(
            socket,
            r#"{"choices":[{"delta":{"role":"assistant","content":null}}]}"#,
        )?;
        let answer = match word {
            "say" | "cut" => rest.to_owned(),
            "pid" => std::process::id().to_string(),
            "crash" => {
                text(socket, "half")?;
                exit(3)
            }
            "abort" => std::process::abort(),
            "stall" => {
                text(socket, "half")?;
                // Pings must not count as progress.
                loop {
                    chunk(socket, ":\n\n")?;
                    thread::sleep(Duration::from_millis(50));
                }
            }
            "endless" => loop {
                text(socket, "more ")?;
                thread::sleep(Duration::from_millis(10));
            },
            // Goes on after the connection was closed.
            "deaf" => loop {
                let _ = text(socket, "more ");
                thread::sleep(Duration::from_millis(10));
            },
            "flood" => loop {
                text(socket, &"x".repeat(100_000))?;
            },
            "memory" => {
                let mut taken = Vec::new();
                for _ in 0..rest.parse::<usize>().unwrap() {
                    // Not zeros, which would take no memory until they are changed.
                    taken.push(vec![1_u8; 1 << 20]);
                }
                format!("took {}", taken.len())
            }
            _ => attempt(word, rest),
        };
        for piece in answer.split_inclusive(' ') {
            text(socket, piece)?;
        }
        let reason = if word == "cut" { "length" } else { "stop" };
        event(
            socket,
            &format!(r#"{{"choices":[{{"delta":{{}},"finish_reason":"{reason}"}}]}}"#),
        )?;
        event(
            socket,
            r#"{"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":3}}"#,
        )?;
        event(socket, "[DONE]")?;
        write!(socket, "0\r\n\r\n").ok()
    }
}

/// The length of a text and 1. The last text says if something else happens.
fn vectors(socket: &mut Socket, texts: &[&str]) -> Option<()> {
    let mut list: Vec<String> = texts
        .iter()
        .enumerate()
        .map(|(at, text)| match *text {
            "pid" => format!(r#"{{"index":{at},"embedding":[{},1]}}"#, std::process::id()),
            "zeros" => format!(r#"{{"index":{at},"embedding":[0,0]}}"#),
            "uneven" => format!(r#"{{"index":{at},"embedding":[1,2,3]}}"#),
            "text" => format!(r#"{{"index":{at},"embedding":["a","b"]}}"#),
            text => format!(r#"{{"index":{at},"embedding":[{},1]}}"#, text.len()),
        })
        .collect();
    match *texts.last()? {
        "too-long" => {
            let error = r#"{"error":{"type":"exceed_context_size_error","message":"x"}}"#;
            return reply(socket, 400, error);
        }
        "far-too-long" => {
            let error =
                r#"{"error":{"type":"server_error","message":"input is too large to process"}}"#;
            return reply(socket, 500, error);
        }
        "none" => drop(list.pop()),
        "crash" => exit(3),
        "wait" => thread::sleep(Duration::from_secs(600)),
        _ => {}
    }
    list.reverse();
    reply(socket, 200, &format!(r#"{{"data":[{}]}}"#, list.join(",")))
}

/// "done", "denied" or another error.
pub fn attempt(what: &str, with: &str) -> String {
    let result = match what {
        "read" => fs::read(with).map(|_| ()),
        "list" => fs::read_dir(with).map(|_| ()),
        "write" => fs::write(with, "x"),
        "delete" => fs::remove_file(with),
        "tcp" => {
            TcpStream::connect_timeout(&with.parse().unwrap(), Duration::from_secs(2)).map(|_| ())
        }
        "udp" => UdpSocket::bind("0.0.0.0:0").and_then(|s| s.send_to(b"x", with).map(|_| ())),
        // Asks the name server at this address directly, and waits for its answer.
        "dns" => UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
            let head = b"\0\x01\x01\0\0\x01\0\0\0\0\0\0";
            let query = [head.as_slice(), b"\x07example\x03com\0\0\x01\0\x01"].concat();
            socket.set_read_timeout(Some(Duration::from_secs(3)))?;
            socket.send_to(&query, with)?;
            socket.recv(&mut [0; 512]).map(|_| ())
        }),
        // Asks the system, which has its own service for that.
        "lookup" => (with, 443).to_socket_addrs().map(|_| ()),
        "listen" => std::net::TcpListener::bind(with).map(|_| ()),
        "run" => Command::new(with).spawn().map(|_| ()),
        #[cfg(unix)]
        "unix" => Socket::connect(with).map(|_| ()),
        #[cfg(target_os = "linux")]
        "kill" => {
            let id = rustix::process::Pid::from_raw(with.parse().unwrap()).unwrap();
            rustix::process::test_kill_process(id).map_err(Into::into)
        }
        #[cfg(target_os = "linux")]
        "mode" => {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(with, fs::Permissions::from_mode(0o777))
        }
        _ => panic!("unknown: {what}"),
    };
    match result {
        Ok(()) => "done".into(),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => "denied".into(),
        Err(error) => format!("{:?}", error.kind()),
    }
}

fn reply(socket: &mut Socket, status: u16, body: &str) -> Option<()> {
    let length = body.len();
    write!(
        socket,
        "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\n\r\n{body}"
    )
    .ok()
}

fn text(socket: &mut Socket, text: &str) -> Option<()> {
    let text = serde_json::to_string(text).unwrap();
    event(
        socket,
        &format!(r#"{{"choices":[{{"delta":{{"content":{text}}}}}]}}"#),
    )
}

fn event(socket: &mut Socket, data: &str) -> Option<()> {
    chunk(socket, &format!("data: {data}\n\n"))
}

fn chunk(socket: &mut Socket, data: &str) -> Option<()> {
    write!(socket, "{:x}\r\n{data}\r\n", data.len()).ok()
}
