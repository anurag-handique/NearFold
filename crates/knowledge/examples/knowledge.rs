//! Shows what is found in text files and what links them: `knowledge <file> <file> ...`. Reads those files
//! only, and changes nothing.

use nearfold_knowledge::{Document, Facts, Kind, Library, Limits, Passage, read, timeline};

fn main() {
    let mut texts: Vec<(String, String)> = Vec::new();
    for path in std::env::args_os().skip(1) {
        match std::fs::read_to_string(&path) {
            Ok(text) => texts.push((path.to_string_lossy().into_owned(), text)),
            Err(error) => eprintln!("{} could not be read: {error}", path.to_string_lossy()),
        }
    }
    let started = std::time::Instant::now();
    let mut all: Vec<Facts> = Vec::new();
    for (at, (name, text)) in texts.iter().enumerate() {
        let passages = [Passage { id: 1, text }];
        let document = Document {
            file: at as i64,
            passages: &passages,
        };
        match read(&document, &Limits::default(), &|| false) {
            Ok(facts) => all.push(facts),
            Err(reason) => eprintln!("{name} was not read: {reason}"),
        }
    }
    println!("Read in {:?}", started.elapsed());
    let name = |file: i64| texts[file as usize].0.as_str();
    let library = Library::new(&all, &[], &[], &[]);
    for kind in [Kind::Organisation, Kind::Person, Kind::Topic] {
        println!("\n{kind:?}");
        for entity in library.entities(kind) {
            let sure = if entity.sure() { "" } else { " (unsure)" };
            println!("  {}{sure}: {} files", entity.name(), entity.files.len());
        }
    }
    println!("\nTimeline");
    let timeline = timeline(&all, &[], false);
    for event in &timeline.events {
        let file = event.found.source.file;
        let line = &texts[file as usize].1[event.found.line.range()];
        println!(
            "  {} {:?} {}: {line}",
            event.when,
            event.found.meaning,
            name(file)
        );
    }
    println!("  {} without a clear date", timeline.open.len());
    println!("\nRelated");
    for facts in &all {
        for related in library.related(facts.file, 5) {
            let because: Vec<&str> = related.because.iter().map(|one| one.key.as_str()).collect();
            println!(
                "  {} and {}: {}",
                name(facts.file),
                name(related.file),
                because.join(", ")
            );
        }
    }
}
