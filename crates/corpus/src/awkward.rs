//! Files and folders that tend to break scanners. The same set every time, whatever the seed.
//!
//! Names ending in a dot or space, and reserved Windows names such as `CON`, are left out: Explorer
//! cannot delete them, so they would be a nuisance to whoever cleans up.

use crate::Writer;
use std::io;
use std::path::Path;

const MODIFIED: u64 = 1_600_000_000;
/// 2 January 1980 and 1 January 2099.
const VERY_OLD: u64 = 315_619_200;
const IN_THE_FUTURE: u64 = 4_070_908_800;

const NAMES: &[&str] = &[
    "हिन्दी रिपोर्ट.txt",
    "日本語の書類.txt",
    "العربية.txt",
    "party 🎉 plan.txt",
    // Look the same, but are two different names: one code point, then letter plus accent.
    "caf\u{e9}.txt",
    "cafe\u{301}.txt",
    // Displays as if it ended in "exe.txt" reversed; the real extension is .exe.txt
    "invoice \u{202e}fdp.exe.txt",
    "100%_done.txt",
    "it's a 'quoted' name; DROP TABLE files;--.txt",
    "&lt;img src=x onerror=alert(1)&gt;.txt",
    "  leading spaces.txt",
    "no extension",
    "many.dots.in.this.name.tar.gz",
    "UPPER.TXT",
];

pub fn write(writer: &mut Writer) -> io::Result<()> {
    let base = Path::new("awkward");
    writer.folder(base)?;

    let names = base.join("names");
    writer.folder(&names)?;
    for name in NAMES {
        writer.file(&names.join(name), b"An awkward name.\n", MODIFIED)?;
    }
    // 255 characters: the longest single name that Windows and Linux both allow.
    let longest = format!("{}.txt", "n".repeat(251));
    writer.file(&names.join(longest), b"A long name.\n", MODIFIED)?;
    // An ordinary file on Windows. Linux hides it, so a scan would skip it there.
    if cfg!(windows) {
        writer.file(
            &names.join(".hidden-style"),
            b"An awkward name.\n",
            MODIFIED,
        )?;
    }
    // Real markup is a legal file name on Linux, but not on Windows.
    if cfg!(unix) {
        let name = names.join("<img src=x onerror=alert(1)>.txt");
        writer.file(&name, b"An awkward name.\n", MODIFIED)?;
    }

    // A path well past the old Windows limit of 260 characters.
    let mut deep = base.join("deep");
    writer.folder(&deep)?;
    for level in 0..8 {
        deep.push(format!("level-{level}-{}", "d".repeat(40)));
        writer.folder(&deep)?;
    }
    writer.file(&deep.join("bottom.txt"), b"A long path.\n", MODIFIED)?;

    let broken = base.join("broken");
    writer.folder(&broken)?;
    let files: &[(&str, &[u8])] = &[
        ("empty.txt", b""),
        ("empty.pdf", b""),
        ("cut short.pdf", b"%PDF-1.7\n1 0 obj\n<< /Type /Cat"),
        ("cut short.zip", b"PK\x03\x04\x14\x00\x00\x00"),
        ("not really.docx", b"This is plain text, not a Word file.\n"),
        ("not really.jpg", b"This is plain text, not a picture.\n"),
        ("invalid utf-8.txt", b"valid \xff\xfe\xc3\x28 invalid\n"),
        ("utf-16.txt", b"\xff\xfeH\x00i\x00\n\x00"),
        ("null bytes.txt", b"before\0\0\0after\n"),
    ];
    for (name, content) in files {
        writer.file(&broken.join(name), content, MODIFIED)?;
    }

    let dates = base.join("dates");
    writer.folder(&dates)?;
    writer.file(&dates.join("very old.txt"), b"1980\n", VERY_OLD)?;
    writer.file(&dates.join("in the future.txt"), b"2099\n", IN_THE_FUTURE)?;

    writer.folder(&base.join("empty folder"))?;

    let links = base.join("links");
    writer.folder(&links)?;
    writer.file(
        &links.join("beside the link.txt"),
        b"Count me once.\n",
        MODIFIED,
    )?;
    match link_to_itself(&writer.root.join(&links)) {
        Ok(()) => writer.summary.links += 1,
        Err(error) => writer.summary.skipped.push(format!("link loop: {error}")),
    }
    Ok(())
}

/// Creates `loop` inside `folder`, pointing back at `folder`.
#[cfg(windows)]
fn link_to_itself(folder: &Path) -> io::Result<()> {
    // A junction needs no administrator rights, but the standard library cannot create one yet.
    // Every argument is fixed text; the folder is passed as the working directory only.
    let result = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J", "loop", "."])
        .current_dir(folder)
        .output()?;
    let link = folder.join("loop");
    if result.status.success() && link.is_symlink() {
        Ok(())
    } else {
        Err(io::Error::other("Windows did not create the junction"))
    }
}

#[cfg(unix)]
fn link_to_itself(folder: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(".", folder.join("loop"))
}
