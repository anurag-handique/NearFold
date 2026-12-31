//! How long a real vault takes: `cargo run --release -p nearfold-vault --example speed`. Works in a temporary folder.
use nearfold_vault::{Cost, Secret, Vault};
use std::{fs::File, io::Write, sync::atomic::AtomicBool, time::Instant};

fn main() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("vault");
    let clock = Instant::now();
    let (mut vault, _) = Vault::create(&folder, "a password for a test", Cost::default()).unwrap();
    println!("make: {:?}", clock.elapsed());
    let mut file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(temp.path().join("large"))
        .unwrap();
    for _ in 0..500 {
        file.write_all(&vec![7; 1 << 20]).unwrap();
    }
    let never = AtomicBool::new(false);
    let clock = Instant::now();
    let item = vault
        .add(&mut file, "large", "", None, &never, |_| {})
        .unwrap();
    println!("add 500 MB and compare it: {:?}", clock.elapsed());
    let clock = Instant::now();
    vault
        .take_out(&item.id, temp.path(), &never, |_| {})
        .unwrap();
    println!("take it out: {:?}", clock.elapsed());
    drop(vault);
    let clock = Instant::now();
    Vault::unlock(&folder, Secret::Password("a password for a test")).unwrap();
    println!("unlock: {:?}", clock.elapsed());
}
