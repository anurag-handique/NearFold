//! Just enough HTTP to talk to llama-server, which is not trusted: every size has a limit.

use nearfold_model_runner::platform::{Address, Socket};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

const LONGEST_LINE: u64 = 16 << 10;
const MOST_HEADERS: usize = 100;
/// How often a waiting read looks whether it was cancelled.
const TICK: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Broken,
    Cancelled,
}

/// Sends one request over its own connection and returns the status and the body. Dropping the body
/// closes the connection, which also makes llama-server stop its answer.
pub fn request<C: Fn() -> bool>(
    address: &Address,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: &[u8],
    cancelled: C,
) -> Result<(u16, Body<C>), Error> {
    let socket = address.connect().map_err(|_| Error::Broken)?;
    request_over(socket, method, path, key, body, cancelled)
}

/// The same over a connection that is already open.
pub fn request_over<C: Fn() -> bool>(
    mut socket: Socket,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: &[u8],
    cancelled: C,
) -> Result<(u16, Body<C>), Error> {
    let broken = |_| Error::Broken;
    socket.set_read_timeout(Some(TICK)).map_err(broken)?;
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(key) = key {
        head += &format!("Authorization: Bearer {key}\r\n");
    }
    head += "\r\n";
    socket.write_all(head.as_bytes()).map_err(broken)?;
    socket.write_all(body).map_err(broken)?;
    receive(Patient { socket, cancelled })
}

fn receive<S: Read, C: Fn() -> bool>(stream: Patient<S, C>) -> Result<(u16, Body<C, S>), Error> {
    let mut stream = BufReader::new(stream);
    let status = line(&mut stream).and_then(|line| {
        let (version, rest) = line.split_once(' ')?;
        let status = rest.get(..3)?.parse().ok()?;
        version.starts_with("HTTP/1.").then_some(status)
    });
    let mut left = Left::UntilClosed;
    let mut headers = 0;
    let complete = loop {
        let Some(header) = line(&mut stream) else {
            break false;
        };
        headers += 1;
        if header.is_empty() {
            break true;
        }
        let Some((name, value)) = header.split_once(':').filter(|_| headers <= MOST_HEADERS) else {
            break false;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            match value.parse() {
                Ok(length) => left = Left::Bytes(length),
                Err(_) => break false,
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            left = Left::NextChunk;
            if !value.eq_ignore_ascii_case("chunked") {
                break false;
            }
        }
    };
    if (stream.get_ref().cancelled)() {
        return Err(Error::Cancelled);
    }
    match status {
        Some(status) if complete => Ok((status, Body { stream, left })),
        _ => Err(Error::Broken),
    }
}

/// Without its line end. `None` if it is cut off, too long or not text.
fn line(stream: &mut impl BufRead) -> Option<String> {
    let mut line = Vec::new();
    stream
        .take(LONGEST_LINE)
        .read_until(b'\n', &mut line)
        .ok()?;
    let line = line.strip_suffix(b"\n")?;
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    String::from_utf8(line.to_vec()).ok()
}

enum Left {
    UntilClosed,
    Bytes(u64),
    /// This many bytes of the current chunk.
    Chunk(u64),
    NextChunk,
    Nothing,
}

pub struct Body<C, S = Socket> {
    stream: BufReader<Patient<S, C>>,
    left: Left,
}

impl<C: Fn() -> bool, S: Read> Read for Body<C, S> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if let Left::NextChunk = self.left {
            let size = line(&mut self.stream)
                .and_then(|line| {
                    let digits = line.split(';').next()?.trim().to_owned();
                    let plain = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
                    u64::from_str_radix(&digits, 16).ok().filter(|_| plain)
                })
                .ok_or(io::ErrorKind::InvalidData)?;
            self.left = match size {
                0 => Left::Nothing,
                size => Left::Chunk(size),
            };
        }
        let most = match self.left {
            Left::Nothing | Left::Bytes(0) => return Ok(0),
            Left::Bytes(left) | Left::Chunk(left) => left,
            Left::UntilClosed | Left::NextChunk => u64::MAX,
        };
        let count = (&mut self.stream).take(most).read(buffer)?;
        let left = most - count as u64;
        match self.left {
            Left::UntilClosed => {}
            _ if count == 0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            Left::Chunk(_) if left == 0 => {
                if line(&mut self.stream).as_deref() != Some("") {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                self.left = Left::NextChunk;
            }
            Left::Chunk(_) => self.left = Left::Chunk(left),
            _ => self.left = Left::Bytes(left),
        }
        Ok(count)
    }
}

/// Waits as long as it takes, unless cancelled. The app has the clock.
struct Patient<S, C> {
    socket: S,
    cancelled: C,
}

impl<S: Read, C: Fn() -> bool> Read for Patient<S, C> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if (self.cancelled)() {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            match self.socket.read(buffer) {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                result => return result,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives one byte at a time, like a slow connection.
    struct Slow<'a>(&'a [u8]);

    impl Read for Slow<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = self.0.len().min(buffer.len()).min(1);
            buffer[..count].copy_from_slice(&self.0[..count]);
            self.0 = &self.0[count..];
            Ok(count)
        }
    }

    fn get(text: &str) -> Option<(u16, String)> {
        let stream = Patient {
            socket: Slow(text.as_bytes()),
            cancelled: || false,
        };
        let (status, mut body) = receive(stream).ok()?;
        let mut text = String::new();
        body.read_to_string(&mut text).ok()?;
        Some((status, text))
    }

    #[test]
    fn reads_the_three_kinds_of_body() {
        let ok = |status, text: &str| Some((status, text.to_owned()));
        assert_eq!(
            get("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi and more"),
            ok(200, "hi")
        );
        assert_eq!(get("HTTP/1.1 503 No\r\n\r\nhi"), ok(503, "hi"));
        assert_eq!(
            get(
                "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n2\r\nhi\r\nA;x\r\n, 23456789\r\n0\r\n\r\n"
            ),
            ok(200, "hi, 23456789")
        );
    }

    #[test]
    fn refuses_what_is_cut_off_or_makes_no_sense() {
        let endless = format!("HTTP/1.1 200 OK\r\n{}", "a: b\r\n".repeat(200));
        let long = format!("HTTP/1.1 200 OK\r\na: {}\r\n\r\n", "b".repeat(20 << 10));
        for text in [
            "",
            "hello\r\n\r\n",
            "HTTP/1.1 200 OK\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhi",
            "HTTP/1.1 200 OK\r\nContent-Length: -5\r\n\r\nhi",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nhi",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhi",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhiya\r\n0\r\n\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n+2\r\nhi\r\n0\r\n\r\n",
            &endless,
            &long,
        ] {
            assert_eq!(get(text), None);
        }
    }
}
