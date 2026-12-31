//! Makes a data folder with one approved folder and Welcome already done, for a test copy of the app.
//!
//! cargo run --release -p nearfold-core --example seed -- <new data folder> <folder to approve>

use nearfold_core::{Engine, Result, SystemFolders};
use std::path::Path;

fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let data = arguments.next().expect("give a new data folder");
    let folder = arguments.next().expect("give the folder to approve");
    let data = Path::new(&data);
    assert!(!data.exists(), "the data folder must not exist yet");
    let engine = Engine::open(data, SystemFolders::default())?;
    engine.with(|index| {
        index.add_root(Path::new(&folder))?;
        index.set_setting("general.welcomeDone", "on")?;
        // The check starts its scans itself.
        index.set_setting("scan.onOpen", "off")
    })?;
    Ok(())
}
