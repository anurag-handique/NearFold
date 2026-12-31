//! Switching on sqlite-vec, and stopping it part of the way, need unsafe code. It is kept to this file.
#![allow(unsafe_code)]

use crate::{Error, Result};
use rusqlite::{Connection, ffi};
use std::ffi::{c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

type Start = unsafe extern "C" fn(
    *mut ffi::sqlite3,
    *mut *mut c_char,
    *const ffi::sqlite3_api_routines,
) -> c_int;

/// Switches on sqlite-vec for this one connection. Every connection that touches the vectors needs it,
/// also one that only deletes. It is compiled in: no file is loaded, and loading extensions stays off.
pub fn register(connection: &Connection) -> Result<()> {
    // SAFETY: the sqlite-vec package declares its start function without arguments. In its C source it is
    // `int sqlite3_vec_init(sqlite3 *, char **, const sqlite3_api_routines *)`, which is `Start`.
    let start = unsafe {
        std::mem::transmute::<unsafe extern "C" fn(), Start>(sqlite_vec::sqlite3_vec_init)
    };
    let mut message: *mut c_char = ptr::null_mut();
    // SAFETY: the handle is open for as long as `connection` is borrowed, and `message` outlives the
    // call. The package is built with SQLITE_CORE, so it uses the SQLite in this program and ignores the
    // third argument. The message is null or made by SQLite, which is what `sqlite3_free` takes.
    let code = unsafe {
        let code = start(connection.handle(), &raw mut message, ptr::null());
        ffi::sqlite3_free(message.cast());
        code
    };
    if code == ffi::SQLITE_OK {
        Ok(())
    } else {
        Err(Error::Failed)
    }
}

/// Runs `work` and asks `cancelled` again and again meanwhile. A yes makes the running statement fail.
pub(crate) fn watched<T>(
    connection: &Connection,
    cancelled: &dyn Fn() -> bool,
    work: impl FnOnce() -> T,
) -> T {
    /// Takes the question away again, also when `work` panics.
    struct Watch<'a>(&'a Connection);
    impl Drop for Watch<'_> {
        fn drop(&mut self) {
            // SAFETY: the connection is still borrowed. A null function removes the earlier one.
            unsafe { ffi::sqlite3_progress_handler(self.0.handle(), 0, None, ptr::null_mut()) };
        }
    }

    unsafe extern "C" fn ask(question: *mut c_void) -> c_int {
        // SAFETY: `question` is the pointer given below, which is valid until `Watch` is dropped.
        let cancelled = unsafe { &*question.cast::<&dyn Fn() -> bool>() };
        // A panic must not reach the C code. Stop instead.
        let stop = catch_unwind(AssertUnwindSafe(cancelled)).unwrap_or(true);
        c_int::from(stop)
    }

    let _watch = Watch(connection);
    // sqlite-vec takes only a few of SQLite's steps for each block of 1,024 vectors, so ask at every step.
    // SAFETY: `cancelled` outlives `_watch`, which removes the function before this returns. SQLite calls
    // it only on the thread that runs a statement on this connection, and the connection cannot be shared.
    unsafe {
        ffi::sqlite3_progress_handler(
            connection.handle(),
            1,
            Some(ask),
            (&raw const cancelled).cast_mut().cast(),
        );
    }
    work()
}
