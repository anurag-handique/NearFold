//! Prints what is found on this PC, and how long it took. Sends and stores nothing.
//! `cargo run --release -p nearfold-hardware --example report -- [folder]`

use std::time::Instant;

fn main() {
    let folder = std::env::args_os()
        .nth(1)
        .map_or_else(std::env::temp_dir, Into::into);
    let started = Instant::now();
    let hardware = nearfold_hardware::detect(&folder);
    let took = started.elapsed();
    println!("{hardware}\nTook {:.1} ms", took.as_secs_f64() * 1000.0);
}
