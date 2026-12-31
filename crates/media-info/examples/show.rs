//! Shows what is read from one or more files: `show <file>...`

use nearfold_media_info::{Limits, read};
use std::time::Instant;

fn main() {
    for path in std::env::args_os().skip(1) {
        let started = Instant::now();
        let result =
            std::fs::File::open(&path).map(|file| read(file, &Limits::default(), &|| false));
        println!("{}", path.to_string_lossy());
        match result {
            Err(_) => println!("  could not be opened"),
            Ok(Err(reason)) => println!("  not read: {reason}"),
            Ok(Ok(info)) => {
                println!("  {info:?}");
                let tags = info.tags;
                println!(
                    "  {:?}",
                    [
                        tags.title,
                        tags.artist,
                        tags.album,
                        tags.album_artist,
                        tags.date,
                        tags.genre,
                        tags.track
                    ]
                );
            }
        }
        println!("  in {:?}", started.elapsed());
    }
}
