// Registers sqlite-vec with the same bundled SQLite Nearfold uses, then runs one search.
use rusqlite::{ffi::sqlite3_auto_extension, Connection};
fn main() {
    unsafe { sqlite3_auto_extension(Some(std::mem::transmute(sqlite_vec::sqlite3_vec_init as *const ()))); }
    let c = Connection::open_in_memory().unwrap();
    let v: String = c.query_row("select vec_version()", [], |r| r.get(0)).unwrap();
    c.execute_batch("create virtual table t using vec0(e float[4]); insert into t(rowid,e) values(1,'[1,0,0,0]'),(2,'[0,1,0,0]');").unwrap();
    let id: i64 = c.query_row("select rowid from t where e match '[0,0.9,0,0]' and k=1", [], |r| r.get(0)).unwrap();
    println!("sqlite {} sqlite-vec {v} nearest={id}", rusqlite::version());
}
