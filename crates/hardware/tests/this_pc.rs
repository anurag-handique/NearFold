//! Runs against the real computer, so it checks what must hold on any of them.

use nearfold_hardware::{Disk, detect, disk};
use std::path::Path;

#[test]
fn this_pc_gives_figures_that_fit_together() {
    let folder = tempfile::tempdir().unwrap();
    let found = detect(folder.path());
    println!("{found}");

    let memory = &found.memory;
    assert!(memory.available.unwrap() <= memory.total.unwrap());
    // Less than this could not run the tests; more means the unit is wrong.
    assert!((1 << 28..1 << 50).contains(&memory.total.unwrap()));

    let processor = &found.processor;
    assert!(processor.cores.unwrap() >= 1);
    assert!(processor.threads.unwrap() >= processor.cores.unwrap());

    assert!(found.disk.free.unwrap() <= found.disk.total.unwrap());
    assert!(found.disk.total.unwrap() > 1 << 28);
}

#[test]
fn a_folder_that_is_not_there_has_unknown_space() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("file.txt");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(disk(&folder.path().join("missing")), Disk::default());
    assert_eq!(disk(&file), Disk::default());
    assert_eq!(disk(Path::new("relative")), Disk::default());
    assert_eq!(disk(Path::new("")), Disk::default());
}

/// The address belongs to nobody, so asking it would take many seconds.
#[cfg(windows)]
#[test]
fn a_network_folder_is_not_asked() {
    let started = std::time::Instant::now();
    for path in [
        r"\\192.0.2.1\share\models",
        r"\\?\UNC\192.0.2.1\share\models",
    ] {
        assert_eq!(disk(Path::new(path)), Disk::default());
    }
    assert!(started.elapsed().as_secs() < 1);
}
