use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{self, BufRead, Read, Write};

/// Writes one message. Does not flush.
pub fn write_line(writer: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message).map_err(|_| io::ErrorKind::InvalidData)?;
    line.push(b'\n');
    writer.write_all(&line)
}

/// Reads one message of at most `longest` bytes. `None` when the other side has closed, or has said
/// something that is not a message; both mean that it must not be used any more.
pub fn read_line<T: DeserializeOwned>(reader: &mut impl BufRead, longest: u64) -> Option<T> {
    let mut line = Vec::new();
    reader.take(longest).read_until(b'\n', &mut line).ok()?;
    // Without its end the line was cut off, by the limit or by a crash.
    let line = line.strip_suffix(b"\n")?;
    serde_json::from_slice(line).ok()
}
