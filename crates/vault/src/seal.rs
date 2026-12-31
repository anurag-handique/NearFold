//! Encryption: small things in one piece, files in many.

use crate::keys::{KEY, random};
use crate::{Problem, Result, step};
use aead_stream::{NewStream, StreamBE32, StreamPrimitive};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use zeroize::{Zeroize, Zeroizing};

pub const NONCE: usize = 24;
pub const TAG: usize = 16;
/// The stream counts pieces in the other five bytes of the nonce.
const STREAM_NONCE: usize = NONCE - 5;
const PIECE: usize = 64 * 1024;
const MARK: &[u8; 8] = b"NFVFILE\x01";

fn cipher(key: &[u8; KEY]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

fn nonce(bytes: &[u8]) -> XNonce {
    let mut nonce = XNonce::default();
    nonce.copy_from_slice(bytes);
    nonce
}

/// Encrypts something small. `about` is not secret, and must be the same when it is opened.
pub fn close(key: &[u8; KEY], with: &[u8; NONCE], plain: &[u8], about: &[u8]) -> Vec<u8> {
    cipher(key)
        .encrypt(
            &nonce(with),
            Payload {
                msg: plain,
                aad: about,
            },
        )
        .expect("a buffer in memory is far below the limit of the cipher")
}

pub fn open(key: &[u8; KEY], with: &[u8], sealed: &[u8], about: &[u8]) -> Result<Vec<u8>> {
    cipher(key)
        .decrypt(
            &nonce(with),
            Payload {
                msg: sealed,
                aad: about,
            },
        )
        .map_err(|_| Problem::Damaged)
}

/// Reads until the buffer is full or the end is reached.
fn fill(from: &mut impl Read, buffer: &mut [u8]) -> Result<usize> {
    let mut full = 0;
    while full < buffer.len() {
        match from.read(&mut buffer[full..]) {
            Ok(0) => break,
            Ok(count) => full += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(full)
}

/// Encrypts a whole file. Returns its size and the hash of what was read.
pub fn close_file(
    key: &[u8; KEY],
    about: &[u8],
    from: &mut impl Read,
    to: &mut impl Write,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(u64, blake3::Hash)> {
    let start: [u8; STREAM_NONCE] = random()?;
    let stream = StreamBE32::from_aead(cipher(key), (&start).into());
    to.write_all(MARK)?;
    to.write_all(&start)?;
    let mut hash = blake3::Hasher::new();
    let (mut now, mut next) = (
        Zeroizing::new(vec![0; PIECE]),
        Zeroizing::new(vec![0; PIECE]),
    );
    let mut size = 0;
    let mut length = fill(from, &mut now)?;
    for number in 0..=u32::MAX {
        if cancel.load(Ordering::Relaxed) {
            return Err(Problem::Cancelled);
        }
        // Whether a piece is the last one is part of its encryption, so a file that was cut off is noticed.
        let following = if length == PIECE {
            fill(from, &mut next)?
        } else {
            0
        };
        let last = following == 0;
        hash.update(&now[..length]);
        size += length as u64;
        let sealed = stream
            .encrypt(
                number,
                last,
                Payload {
                    msg: &now[..length],
                    aad: about,
                },
            )
            .map_err(|_| Problem::Damaged)?;
        to.write_all(&sealed)?;
        step();
        progress(size);
        if last {
            return Ok((size, hash.finalize()));
        }
        std::mem::swap(&mut now, &mut next);
        length = following;
    }
    // More than 256 TB.
    Err(Problem::File(ErrorKind::FileTooLarge))
}

/// Decrypts a file piece by piece. Every piece is checked before `sink` gets it, and the hash at the end.
/// What came before a damaged piece was handed over already: a caller that writes must throw that away.
pub fn open_file(
    key: &[u8; KEY],
    about: &[u8],
    from: &mut impl Read,
    hash: &[u8; 32],
    cancel: &AtomicBool,
    sink: &mut dyn FnMut(&[u8]) -> Result<bool>,
) -> Result<()> {
    let mut start = [0; 8 + STREAM_NONCE];
    if fill(from, &mut start)? < start.len() || !start.starts_with(MARK) {
        return Err(Problem::Damaged);
    }
    let start: [u8; STREAM_NONCE] = crate::keys::array(&start, 8);
    let stream = StreamBE32::from_aead(cipher(key), (&start).into());
    let mut found = blake3::Hasher::new();
    let (mut now, mut next) = (vec![0; PIECE + TAG], vec![0; PIECE + TAG]);
    let mut length = fill(from, &mut now)?;
    for number in 0..=u32::MAX {
        if cancel.load(Ordering::Relaxed) {
            return Err(Problem::Cancelled);
        }
        let following = if length == now.len() {
            fill(from, &mut next)?
        } else {
            0
        };
        let last = following == 0;
        let mut plain = stream
            .decrypt(
                number,
                last,
                Payload {
                    msg: &now[..length],
                    aad: about,
                },
            )
            .map_err(|_| Problem::Damaged)?;
        found.update(&plain);
        let more = sink(&plain);
        plain.zeroize();
        if !more? {
            return Ok(());
        }
        if last {
            return if found.finalize() == *hash {
                Ok(())
            } else {
                Err(Problem::Damaged)
            };
        }
        std::mem::swap(&mut now, &mut next);
        length = following;
    }
    Err(Problem::Damaged)
}
